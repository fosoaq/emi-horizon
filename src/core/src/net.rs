//! Pure binary wire codec for EMI's optional client-server multiplayer packets.
//!
//! Mirrors `EmiNetwork.java` (`emi:ping`, `emi:create_item`, `emi:command`, `emi:chess`) from
//! https://github.com/emilyploszaj/emi (MIT). Zero external dependencies.

pub const CHANNEL_PING: &str = "emi:ping";
pub const CHANNEL_CREATE_ITEM: &str = "emi:create_item";
pub const CHANNEL_COMMAND: &str = "emi:command";
pub const CHANNEL_CHESS: &str = "emi:chess";

/// `emi:ping` (S2C): tells the client that the server runs EMI and whether server-side cheat
/// item creation is permitted for this player.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PingPacket {
    pub cheat_allowed: bool,
}

/// `emi:create_item` (C2S): asks the server to grant an item stack directly (avoiding `/give`
/// chat spam when the server has EMI installed).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CreateItemPacket {
    /// `0` = give stack to inventory, `1` = give 1 to inventory.
    pub mode: u8,
    pub item_id: String,
    pub count: u32,
    /// Optional JSON components object (`{"minecraft:potion_contents":{"potion":"minecraft:water"}}`), or empty.
    pub components_json: String,
}

/// `emi:command` (S2C): instructs the client to open a recipe, Recipe Tree, or default resolution.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EmiCommandKind {
    ViewRecipe = 0,
    ViewTree = 1,
    TreeGoal = 2,
    TreeResolution = 3,
}

impl EmiCommandKind {
    pub fn from_u8(v: u8) -> Option<Self> {
        match v {
            0 => Some(Self::ViewRecipe),
            1 => Some(Self::ViewTree),
            2 => Some(Self::TreeGoal),
            3 => Some(Self::TreeResolution),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CommandPacket {
    pub kind: EmiCommandKind,
    pub arg: String,
}

/// `emi:chess` (Bidirectional): multiplayer EMI Chess synchronization between two players.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChessAction {
    Invite,
    Accept,
    Move { from: u8, to: u8, promo: u8 },
    Restart,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChessPacket {
    /// On C2S: target opponent player name. On S2C: sender player name.
    pub peer_name: String,
    pub action: ChessAction,
}

fn write_str(buf: &mut Vec<u8>, s: &str) {
    let bytes = s.as_bytes();
    let len = bytes.len().min(u16::MAX as usize) as u16;
    buf.extend_from_slice(&len.to_le_bytes());
    buf.extend_from_slice(&bytes[..len as usize]);
}

fn read_str<'a>(data: &'a [u8], pos: &mut usize) -> Option<String> {
    if *pos + 2 > data.len() {
        return None;
    }
    let len = u16::from_le_bytes([data[*pos], data[*pos + 1]]) as usize;
    *pos += 2;
    if *pos + len > data.len() {
        return None;
    }
    let s = std::str::from_utf8(&data[*pos..*pos + len]).ok()?.to_owned();
    *pos += len;
    Some(s)
}

impl PingPacket {
    pub fn encode(&self) -> Vec<u8> {
        vec![u8::from(self.cheat_allowed)]
    }

    pub fn decode(bytes: &[u8]) -> Option<Self> {
        let flag = *bytes.first()?;
        Some(Self { cheat_allowed: flag != 0 })
    }
}

impl CreateItemPacket {
    pub fn encode(&self) -> Vec<u8> {
        let mut buf = Vec::with_capacity(16 + self.item_id.len() + self.components_json.len());
        buf.push(self.mode);
        buf.extend_from_slice(&self.count.to_le_bytes());
        write_str(&mut buf, &self.item_id);
        write_str(&mut buf, &self.components_json);
        buf
    }

    pub fn decode(bytes: &[u8]) -> Option<Self> {
        if bytes.len() < 5 {
            return None;
        }
        let mode = bytes[0];
        let count = u32::from_le_bytes([bytes[1], bytes[2], bytes[3], bytes[4]]);
        let mut pos = 5;
        let item_id = read_str(bytes, &mut pos)?;
        let components_json = read_str(bytes, &mut pos)?;
        if item_id.is_empty() || count == 0 || count > 99 {
            return None;
        }
        Some(Self { mode, item_id, count, components_json })
    }
}

impl CommandPacket {
    pub fn encode(&self) -> Vec<u8> {
        let mut buf = Vec::with_capacity(4 + self.arg.len());
        buf.push(self.kind as u8);
        write_str(&mut buf, &self.arg);
        buf
    }

    pub fn decode(bytes: &[u8]) -> Option<Self> {
        let kind = EmiCommandKind::from_u8(*bytes.first()?)?;
        let mut pos = 1;
        let arg = read_str(bytes, &mut pos)?;
        Some(Self { kind, arg })
    }
}

impl ChessPacket {
    pub fn encode(&self) -> Vec<u8> {
        let mut buf = Vec::with_capacity(8 + self.peer_name.len());
        write_str(&mut buf, &self.peer_name);
        match self.action {
            ChessAction::Invite => buf.push(0),
            ChessAction::Accept => buf.push(1),
            ChessAction::Move { from, to, promo } => {
                buf.push(2);
                buf.push(from);
                buf.push(to);
                buf.push(promo);
            }
            ChessAction::Restart => buf.push(3),
        }
        buf
    }

    pub fn decode(bytes: &[u8]) -> Option<Self> {
        let mut pos = 0;
        let peer_name = read_str(bytes, &mut pos)?;
        let tag = *bytes.get(pos)?;
        pos += 1;
        let action = match tag {
            0 => ChessAction::Invite,
            1 => ChessAction::Accept,
            2 => {
                let from = *bytes.get(pos)?;
                let to = *bytes.get(pos + 1)?;
                let promo = *bytes.get(pos + 2)?;
                if from >= 64 || to >= 64 {
                    return None;
                }
                ChessAction::Move { from, to, promo }
            }
            3 => ChessAction::Restart,
            _ => return None,
        };
        Some(Self { peer_name, action })
    }
}
