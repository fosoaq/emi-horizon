//! Optional client-server EMI networking channels (`emi:ping`, `emi:create_item`, `emi:command`,
//! `emi:chess`) registered via Horizon's `PayloadRegistrar::optional()`.
//!
//! Works both when installed client-only (`side = "client"`) against vanilla/third-party Horizon
//! servers (optional channels are skipped cleanly and EMI never blocks joining) and on integrated
//! or EMI-enabled servers.

use std::sync::{Arc, Mutex};

use emi_core::model::ItemEntry;
use emi_core::net::{
    CHANNEL_CHESS, CHANNEL_COMMAND, CHANNEL_CREATE_ITEM, CHANNEL_PING, ChessPacket, CommandPacket, CreateItemPacket,
    PingPacket,
};
use mod_api::{
    ClientHost, IPayloadContext, IPayloadHandler, Identifier, ItemStack, PayloadBytes, PayloadHandleError, PayloadId,
    PlayerRef, Registrar, ServerHost,
};

#[derive(Default)]
pub struct ClientNetInbox {
    pub ping: Option<PingPacket>,
    pub commands: Vec<CommandPacket>,
    pub chess: Vec<ChessPacket>,
}

struct ClientPingHandler(Arc<Mutex<ClientNetInbox>>);
impl IPayloadHandler for ClientPingHandler {
    fn handle(&self, bytes: PayloadBytes, _ctx: &mut dyn IPayloadContext) -> Result<(), PayloadHandleError> {
        if let Some(pkt) = PingPacket::decode(&bytes.0) {
            if let Ok(mut inbox) = self.0.lock() {
                inbox.ping = Some(pkt);
            }
        }
        Ok(())
    }
}

struct ClientCommandHandler(Arc<Mutex<ClientNetInbox>>);
impl IPayloadHandler for ClientCommandHandler {
    fn handle(&self, bytes: PayloadBytes, _ctx: &mut dyn IPayloadContext) -> Result<(), PayloadHandleError> {
        if let Some(pkt) = CommandPacket::decode(&bytes.0) {
            if let Ok(mut inbox) = self.0.lock() {
                inbox.commands.push(pkt);
            }
        }
        Ok(())
    }
}

struct ClientChessHandler(Arc<Mutex<ClientNetInbox>>);
impl IPayloadHandler for ClientChessHandler {
    fn handle(&self, bytes: PayloadBytes, _ctx: &mut dyn IPayloadContext) -> Result<(), PayloadHandleError> {
        if let Some(pkt) = ChessPacket::decode(&bytes.0) {
            if let Ok(mut inbox) = self.0.lock() {
                inbox.chess.push(pkt);
            }
        }
        Ok(())
    }
}

struct ServerCreateItemHandler;
impl IPayloadHandler for ServerCreateItemHandler {
    fn handle(&self, bytes: PayloadBytes, ctx: &mut dyn IPayloadContext) -> Result<(), PayloadHandleError> {
        let Some(pkt) = CreateItemPacket::decode(&bytes.0) else {
            return Ok(());
        };
        let Ok(player) = ctx.player() else {
            return Ok(());
        };
        let Ok(host) = ctx.server_host() else {
            return Ok(());
        };
        let allowed = player.is_creative(host).unwrap_or(false) || player.permission_level(host).unwrap_or(0) >= 2;
        if !allowed {
            return Ok(());
        }
        let stack = build_server_stack(host, &pkt);
        if let Some(stack) = stack {
            let _ = player.give_stack(host, stack);
        }
        Ok(())
    }
}

fn build_server_stack(host: &dyn ServerHost, pkt: &CreateItemPacket) -> Option<ItemStack> {
    let count = pkt.count.clamp(1, 99);
    if !pkt.components_json.is_empty() {
        let json = format!("{{\"id\":\"{}\",\"count\":{},\"components\":{}}}", pkt.item_id, count, pkt.components_json);
        if let Ok(Some(stack)) = host.recipe_result(&json) {
            return Some(stack);
        }
    }
    let id = Identifier::parse(&pkt.item_id).ok()?;
    let key = host.item_key(&id)?;
    ItemStack::new(key, count).or_else(|| Some(ItemStack::of(key)))
}

struct ServerChessHandler;
impl IPayloadHandler for ServerChessHandler {
    fn handle(&self, bytes: PayloadBytes, ctx: &mut dyn IPayloadContext) -> Result<(), PayloadHandleError> {
        let Some(pkt) = ChessPacket::decode(&bytes.0) else {
            return Ok(());
        };
        let Ok(sender) = ctx.player() else {
            return Ok(());
        };
        let Ok(host) = ctx.server_host() else {
            return Ok(());
        };
        let Some(sender_name) = sender.name(host) else {
            return Ok(());
        };
        let Some(target) = host.players().player_by_name(&pkt.peer_name) else {
            return Ok(());
        };
        let relayed = ChessPacket { peer_name: sender_name, action: pkt.action };
        let _ = target.send_payload(host, &PayloadId(CHANNEL_CHESS.into()), PayloadBytes(relayed.encode()));
        Ok(())
    }
}

/// Register all 4 optional EMI networking channels during `Hooks::register`.
pub fn register_payloads(registrar: &mut dyn Registrar, inbox: Arc<Mutex<ClientNetInbox>>) {
    let mut reg = registrar.payload_handlers();
    let mut opt = reg.registrar("1").optional();
    opt.play_to_client(PayloadId(CHANNEL_PING.into()), Some(Arc::new(ClientPingHandler(Arc::clone(&inbox)))));
    opt.play_to_client(PayloadId(CHANNEL_COMMAND.into()), Some(Arc::new(ClientCommandHandler(Arc::clone(&inbox)))));
    opt.play_to_server(PayloadId(CHANNEL_CREATE_ITEM.into()), Arc::new(ServerCreateItemHandler));
    opt.play_bidirectional(
        PayloadId(CHANNEL_CHESS.into()),
        Arc::new(ServerChessHandler),
        Some(Arc::new(ClientChessHandler(inbox))),
    );
}

/// Send `emi:ping` to a joining player on a server running EMI.
pub fn send_ping_on_login(host: &mut dyn ServerHost, player: PlayerRef) {
    let cheat_allowed = player.is_creative(host).unwrap_or(false) || player.permission_level(host).unwrap_or(0) >= 2;
    let pkt = PingPacket { cheat_allowed };
    let _ = player.send_payload(host, &PayloadId(CHANNEL_PING.into()), PayloadBytes(pkt.encode()));
}

/// Attempt to send `emi:create_item` to an EMI-enabled server (returns `true` if queued).
pub fn try_send_create_item(host: &mut dyn ClientHost, entry: &ItemEntry, count: u32, full: bool) -> bool {
    let components_json = if let Some(raw) = entry.components.strip_prefix("json:") {
        raw.to_owned()
    } else if let Some(pot) = entry.components.split("potion:\"").nth(1).and_then(|r| r.split('"').next()) {
        format!("{{\"minecraft:potion_contents\":{{\"potion\":\"{pot}\"}}}}")
    } else {
        String::new()
    };
    let pkt = CreateItemPacket {
        mode: if full { 0 } else { 1 },
        item_id: entry.id.clone(),
        count: count.clamp(1, 99),
        components_json,
    };
    host.send_payload_to_server(&PayloadId(CHANNEL_CREATE_ITEM.into()), PayloadBytes(pkt.encode())).is_ok()
}

/// Send an `emi:chess` packet to the server for relay to `peer_name`.
pub fn send_chess_packet(host: &mut dyn ClientHost, pkt: &ChessPacket) -> bool {
    host.send_payload_to_server(&PayloadId(CHANNEL_CHESS.into()), PayloadBytes(pkt.encode())).is_ok()
}
