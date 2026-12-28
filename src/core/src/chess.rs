//! Playable 8x8 Chess minigame for `SidebarType::Chess` (ported from `EmiChess.java`, MIT).
//!
//! Shown when a sidebar has `SidebarType::Chess` configured on an 8x8 Modern grid.
//! Pieces map to distinctive vanilla items (white = quartz/iron/gold/diamond, black = coal/obsidian/netherite).

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    White,
    Black,
}

impl Side {
    pub fn flip(self) -> Self {
        match self {
            Self::White => Self::Black,
            Self::Black => Self::White,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PieceKind {
    Pawn,
    Rook,
    Knight,
    Bishop,
    Queen,
    King,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Piece {
    pub side: Side,
    pub kind: PieceKind,
}

impl Piece {
    /// Vanilla item id representing this chess piece on the 8x8 EMI grid.
    pub fn item_id(self) -> &'static str {
        match (self.side, self.kind) {
            (Side::White, PieceKind::Pawn) => "minecraft:iron_nugget",
            (Side::White, PieceKind::Rook) => "minecraft:quartz_pillar",
            (Side::White, PieceKind::Knight) => "minecraft:iron_horse_armor",
            (Side::White, PieceKind::Bishop) => "minecraft:amethyst_shard",
            (Side::White, PieceKind::Queen) => "minecraft:diamond",
            (Side::White, PieceKind::King) => "minecraft:golden_helmet",
            (Side::Black, PieceKind::Pawn) => "minecraft:coal",
            (Side::Black, PieceKind::Rook) => "minecraft:deepslate_bricks",
            (Side::Black, PieceKind::Knight) => "minecraft:leather_horse_armor",
            (Side::Black, PieceKind::Bishop) => "minecraft:echo_shard",
            (Side::Black, PieceKind::Queen) => "minecraft:netherite_ingot",
            (Side::Black, PieceKind::King) => "minecraft:netherite_helmet",
        }
    }

    pub fn value(self) -> i32 {
        match self.kind {
            PieceKind::Pawn => 10,
            PieceKind::Knight | PieceKind::Bishop => 30,
            PieceKind::Rook => 50,
            PieceKind::Queen => 90,
            PieceKind::King => 900,
        }
    }
}

#[derive(Clone, Debug)]
pub struct ChessBoard {
    pub squares: [Option<Piece>; 64],
    pub turn: Side,
    pub selected: Option<usize>,
    pub last_move: Option<(usize, usize)>,
}

impl Default for ChessBoard {
    fn default() -> Self {
        let mut squares = [None; 64];
        let back = [
            PieceKind::Rook,
            PieceKind::Knight,
            PieceKind::Bishop,
            PieceKind::Queen,
            PieceKind::King,
            PieceKind::Bishop,
            PieceKind::Knight,
            PieceKind::Rook,
        ];
        for col in 0..8 {
            squares[col] = Some(Piece { side: Side::Black, kind: back[col] });
            squares[8 + col] = Some(Piece { side: Side::Black, kind: PieceKind::Pawn });
            squares[48 + col] = Some(Piece { side: Side::White, kind: PieceKind::Pawn });
            squares[56 + col] = Some(Piece { side: Side::White, kind: back[col] });
        }
        Self { squares, turn: Side::White, selected: None, last_move: None }
    }
}

impl ChessBoard {
    pub fn reset(&mut self) {
        *self = Self::default();
    }

    /// Generate pseudo-legal moves from square `from` (`0..64`).
    pub fn legal_moves_from(&self, from: usize) -> Vec<usize> {
        let Some(piece) = self.squares.get(from).copied().flatten() else {
            return Vec::new();
        };
        let r = (from / 8) as i32;
        let c = (from % 8) as i32;
        let mut out = Vec::new();
        let in_bounds = |rr: i32, cc: i32| (0..8).contains(&rr) && (0..8).contains(&cc);
        let idx = |rr: i32, cc: i32| (rr * 8 + cc) as usize;

        match piece.kind {
            PieceKind::Pawn => {
                let dir = if piece.side == Side::White { -1 } else { 1 };
                let start_row = if piece.side == Side::White { 6 } else { 1 };
                if in_bounds(r + dir, c) && self.squares[idx(r + dir, c)].is_none() {
                    out.push(idx(r + dir, c));
                    if r == start_row && in_bounds(r + 2 * dir, c) && self.squares[idx(r + 2 * dir, c)].is_none() {
                        out.push(idx(r + 2 * dir, c));
                    }
                }
                for dc in [-1, 1] {
                    if in_bounds(r + dir, c + dc) {
                        let dst = idx(r + dir, c + dc);
                        if self.squares[dst].is_some_and(|p| p.side != piece.side) {
                            out.push(dst);
                        }
                    }
                }
            }
            PieceKind::Knight => {
                for (dr, dc) in [(-2, -1), (-2, 1), (-1, -2), (-1, 2), (1, -2), (1, 2), (2, -1), (2, 1)] {
                    if in_bounds(r + dr, c + dc) {
                        let dst = idx(r + dr, c + dc);
                        if self.squares[dst].is_none_or(|p| p.side != piece.side) {
                            out.push(dst);
                        }
                    }
                }
            }
            PieceKind::King => {
                for dr in -1..=1 {
                    for dc in -1..=1 {
                        if (dr != 0 || dc != 0) && in_bounds(r + dr, c + dc) {
                            let dst = idx(r + dr, c + dc);
                            if self.squares[dst].is_none_or(|p| p.side != piece.side) {
                                out.push(dst);
                            }
                        }
                    }
                }
            }
            PieceKind::Rook | PieceKind::Bishop | PieceKind::Queen => {
                let dirs: &[(i32, i32)] = match piece.kind {
                    PieceKind::Rook => &[(-1, 0), (1, 0), (0, -1), (0, 1)],
                    PieceKind::Bishop => &[(-1, -1), (-1, 1), (1, -1), (1, 1)],
                    _ => &[(-1, 0), (1, 0), (0, -1), (0, 1), (-1, -1), (-1, 1), (1, -1), (1, 1)],
                };
                for &(dr, dc) in dirs {
                    let mut rr = r + dr;
                    let mut cc = c + dc;
                    while in_bounds(rr, cc) {
                        let dst = idx(rr, cc);
                        match self.squares[dst] {
                            None => out.push(dst),
                            Some(other) => {
                                if other.side != piece.side {
                                    out.push(dst);
                                }
                                break;
                            }
                        }
                        rr += dr;
                        cc += dc;
                    }
                }
            }
        }
        out
    }

    /// Click square `sq` (`0..64`) as White; plays a Black AI reply after a valid White move.
    pub fn click_square(&mut self, sq: usize) -> bool {
        if sq >= 64 {
            return false;
        }
        if let Some(sel) = self.selected {
            if sel == sq {
                self.selected = None;
                return false;
            }
            if self.legal_moves_from(sel).contains(&sq) {
                self.apply_move(sel, sq);
                self.selected = None;
                if self.turn == Side::Black {
                    self.play_ai_reply();
                }
                return true;
            }
        }
        if self.squares[sq].is_some_and(|p| p.side == self.turn) {
            self.selected = Some(sq);
            return true;
        }
        self.selected = None;
        false
    }

    /// Click square `sq` in multiplayer mode for `my_side`. Returns `Some((from, to))` when a move
    /// is executed (no AI reply is played).
    pub fn click_square_multiplayer(&mut self, sq: usize, my_side: Side) -> Option<(usize, usize)> {
        if sq >= 64 || self.turn != my_side {
            return None;
        }
        if let Some(sel) = self.selected {
            if sel == sq {
                self.selected = None;
                return None;
            }
            if self.legal_moves_from(sel).contains(&sq) {
                self.apply_move(sel, sq);
                self.selected = None;
                return Some((sel, sq));
            }
        }
        if self.squares[sq].is_some_and(|p| p.side == my_side) {
            self.selected = Some(sq);
        } else {
            self.selected = None;
        }
        None
    }

    /// Apply a remote opponent's move received over `emi:chess`.
    pub fn apply_remote_move(&mut self, from: usize, to: usize) -> bool {
        if from >= 64 || to >= 64 || !self.legal_moves_from(from).contains(&to) {
            return false;
        }
        self.apply_move(from, to);
        self.selected = None;
        true
    }

    fn apply_move(&mut self, from: usize, to: usize) {
        let mut piece = self.squares[from].take();
        if let Some(p) = &mut piece {
            if p.kind == PieceKind::Pawn && (to / 8 == 0 || to / 8 == 7) {
                p.kind = PieceKind::Queen;
            }
        }
        self.squares[to] = piece;
        self.last_move = Some((from, to));
        self.turn = self.turn.flip();
    }

    fn play_ai_reply(&mut self) {
        let mut best: Option<(i32, usize, usize)> = None;
        for from in 0..64 {
            if !self.squares[from].is_some_and(|p| p.side == Side::Black) {
                continue;
            }
            for to in self.legal_moves_from(from) {
                let capture = self.squares[to].map_or(0, Piece::value);
                let center_bonus = if (2..=5).contains(&(to / 8)) && (2..=5).contains(&(to % 8)) { 2 } else { 0 };
                let advance = (to / 8) as i32;
                let score = capture * 10 + center_bonus + advance;
                if best.is_none_or(|(bs, _, _)| score > bs) {
                    best = Some((score, from, to));
                }
            }
        }
        if let Some((_, from, to)) = best {
            self.apply_move(from, to);
        } else {
            self.reset();
        }
    }
}
