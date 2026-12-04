use crate::error::{Result, Error};

use super::pieces::{PieceType, Color, Occupier, Moov};

// TODO: Bitboard are backwards from description and that is making
// location and square wierd to work with, especially when printed.
// Currently everything has been forced to work, but would be good idea
// to make it correct. Currently 0 is h1 instead of a1.
// I guess this is technically not an issue, and can be left this way.

// For pawn, mut leave a "crumb" behind if moved 2 spaces on first move so
// that another pawn can au-passant to capture.

// Bitboard is h1 -> a1 -> h2 -> a2... -> a8
#[derive(Debug, PartialEq, Default, Clone, Copy)]
pub struct BitBoard {
    pub bits: u64,
}

#[derive(Copy, Clone, Debug, PartialEq)]
pub struct Square {
    // 64 is invalid.
    bits: u8, // From h1 -> a1 -> a2 -> a8.
}

impl BitBoard {
    pub fn new() -> Self {
        Self { bits: 0 }
    }

    pub fn set_val(val: u64) -> Self {
        Self { bits: val }
    }

    pub fn from_square(sq: Square) -> Self {
        if sq == Square::none() {
            return Self::new();
        }

        let mut bytes: u64 = 0b0000_0001;
        bytes << sq.bits;
        Self::set_val(bytes)
    }

    /// Calculates how many pieces there are.
    pub fn how_many(self) -> u32 {
        self.bits.count_ones()
    }

    pub fn combine(&mut self, other: Self) {
        self.bits |= other.bits;
    }

    pub fn clear_lowest(&mut self) {
        self.bits &= (self.bits - 1);
    }

    pub fn remove(&mut self, other: Self) {
        self.bits &= !other.bits;
    }

    pub fn and(&mut self, other: Self) {
        self.bits &= other.bits;
    }

    // pub fn start(piece: PieceType, color: Color) -> Self {
    //     Self { bits: }
    // }
}

impl Square {
    pub fn new() -> Self {
        Self { bits: 0 }
    }

    pub fn none() -> Self {
        Self { bits: 65 }
    }

    pub(crate) fn set(val: u8) -> Self {
        Self { bits: val }
    }

    /// Check if square is valid.
    pub(crate) fn check(&self) -> bool {
        if self.bits > 63 {
            return false;
        }

        true
    }

    pub(crate) fn index(&self) -> usize {
        self.bits as usize
    }

    pub(crate) fn val(&self) -> u64 {
        self.bits as u64
    }

    pub(crate) fn err() -> Self {
        Self { bits: 64 }
    }

    pub(crate) fn bits(&self) -> u16 {
        if self.bits > 63 {
            panic!("Tried to get square bits while err");
            return 0;
        }
        self.bits as u16
    }
}

// impl Div for Square {
//
// }

// Hopping piece movements.
pub const K_MOVS: [u64; 64] = include!(
    "../../bitboard_generator/bitboards/k.txt"
);

pub const N_MOVS: [u64; 64] = include!(
    "../../bitboard_generator/bitboards/n.txt"
);

pub const WP_MOVS: [u64; 64] = include!(
    "../../bitboard_generator/bitboards/wp.txt"
);

pub const BP_MOVS: [u64; 64] = include!(
    "../../bitboard_generator/bitboards/bp.txt"
);

pub const WP_CAPT: [u64; 64] = include!(
    "../../bitboard_generator/bitboards/wpc.txt"
);

pub const BP_CAPT: [u64; 64] = include!(
    "../../bitboard_generator/bitboards/bpc.txt"
);

// Blocker masks.
pub const R_MASK: [u64; 64] = include!(
    "../../bitboard_generator/bitboards/r.txt"
);

pub const B_MASK: [u64; 64] = include!(
    "../../bitboard_generator/bitboards/b.txt"
);

pub(crate) const WHITE_TO_MOVE: u8 = 0b1000_0000; // White's turn to move.
pub(crate) const BLACK_TO_MOVE: u8 = 0b0000_0000; // Black's turn to move.
pub(crate) const WHITE_OO: u8 = 0b0000_0001; // White can short castle
pub(crate) const WHITE_OOO: u8 = 0b0000_0010; // White can long castle
pub(crate) const BLACK_OO: u8 = 0b0000_0100; // Black can short castle
pub(crate) const BLACK_OOO: u8 = 0b0000_1000; // Black can long castle
pub(crate) const NO_CASTLE: u8 = 0b0000_0000;
pub(crate) const ANY_CASTLE: u8 = 0b0000_1111;
pub(crate) const DEFAULT_RIGHTS: u8 = 0b1000_1111;

// Stores if the rooks or kings have moved to stop casttle rights
// and other boardstate stuff.
#[derive(Debug, PartialEq, Clone, Copy)]
pub(crate) struct Rights {
    bits: u8,
}

impl Rights {
    pub(crate) fn new() -> Self {
        Self {
            bits: DEFAULT_RIGHTS,
        }
    }

    /// Grant a specific castling right.
    pub(crate) fn grant(&mut self, right: u8) {
        self.bits |= right;
    }

    /// Revoke a specific castling right.
    pub(crate) fn revoke(&mut self, right: u8) {
        self.bits &= !right;
    }

    /// Check if a specific castling right is available.
    pub(crate) fn has(&mut self, right: u8) -> bool {
        (self.bits & right) == right
    }

    pub(crate) fn turn(&self) -> Color {
        match self.bits & WHITE_TO_MOVE {
            WHITE_TO_MOVE => Color::White,
            _ => Color::Black,
        }
    }

    pub(crate) fn set_turn(&mut self, color: Color) {
        match color {
            Color::White => self.bits |= WHITE_TO_MOVE,
            Color::Black => self.bits &= !WHITE_TO_MOVE,
        }
    }

    pub(crate) fn next_turn(&mut self) {
        self.bits ^= WHITE_TO_MOVE;
    }
}

#[derive(Debug, PartialEq, Clone, Copy)]
pub struct BoardState {
    pieces: [[BitBoard; 6]; 2],
    crumb: Square, // Square where you can capture the invisible pawn.
    rights: Rights,
    occupancies: [BitBoard; 3],
}

impl BoardState {
    fn new() -> Self {
        Self {
            pieces: [[BitBoard::new(); 6]; 2],
            crumb: Square::none(),
            rights: Rights::new(),
            occupancies: [BitBoard::new(); 3],
        }
    }

    /// Get all of the squares a pice of certain type and color is on.
    pub(crate) fn squares(&self,
        piece: PieceType,
        color: Color
    ) -> [Square; 10] {
        let mut squares = [Square::none(); 10];
        let mut index = 0;
        let mut bb = self.pieces[color as usize][piece as usize].bits;

        // 10 is the max number of pieces of a type possible, Squares is
        // Square::none terminated or last is 10.
        while bb != 0 && index < 10 {
            // Get the index of the lowest set bit (0-63).
            let square = bb.trailing_zeros() as u8;

            squares[index] = Square::set(square);
            index += 1;

            // Clear the lowest set bit.
            bb &= bb - 1;
            // Find then return all of the squares that piecetype of that
            // color are on.
        }
        squares
    }

    /// Get the bitboard of a piece in the BoardState.
    pub(crate) fn get_bb(
        &self,
        piece: PieceType,
        color: Color
    ) -> BitBoard {
        self.pieces[color as usize][piece as usize]
    }

    pub(crate) fn occupancy(&self, occ: Occupier) -> BitBoard {
        self.occupancies[occ as usize]
    }

    /// Creates new BoardState with moov.
    pub(crate) fn from_moov(&self, moov: Moov) -> Self {
        let mut out = *self;

        // Get color from BoardState.
        let color = out.turn();

        let from_square = moov.start();
        let to_square = moov.end();

        // Moov piece in friendly occupancy.
        // TODO: Maybe make this safer without xor?
        out.occupancies[color as usize].bits ^= 1u64 << from_square.val();
        out.occupancies[color as usize].bits ^= 1u64 << to_square.val();

        // Remove captured piece in foe ocupancy.
        out.occupancies[color.other() as usize]
            .bits &= !(1u64 << to_square.val());

        // Update both occupancy.
        out.occupancies[Occupier::Both as usize].bits =
            out.occupancies[Occupier::White as usize].bits
            | out.occupancies[Occupier::Black as usize].bits;

        // Find Piece.
        // Stop once piecetype is found.
        for bb in out.pieces[color as usize].iter_mut() {
            if bb.bits & (1u64 << from_square.val()) != 0 {
                // Remove moved piece.
                // TODO: Maybe consider not using xor?
                bb.bits ^= 1u64 << from_square.val();

                // Add new moved piece.
                bb.bits ^= 1u64 << to_square.val();

                break;
            }
        }

        // Remove captured piece if present.
        for bb in out.pieces[color.other() as usize].iter_mut() {
            //
            bb.bits &= !(1u64 << to_square.val());
        }

        out.rights.next_turn();

        out
    }

    pub(crate) fn turn(&self) -> Color {
        self.rights.turn()
    }

    pub(crate) fn set_turn(&mut self, color: Color) {
        self.rights.set_turn(color);
    }

    pub fn crumb(&self) -> BitBoard {
        BitBoard::from_square(self.crumb)
    }
}

// Starting positions.
const WHITE_P_SP: u64 = 65280;
const WHITE_N_SP: u64 = 66;
const WHITE_B_SP: u64 = 36;
const WHITE_R_SP: u64 = 129;
const WHITE_Q_SP: u64 = 16;
const WHITE_K_SP: u64 = 8;
const BLACK_P_SP: u64 = 71776119061217280;
const BLACK_N_SP: u64 = 4755801206503243776;
const BLACK_B_SP: u64 = 2594073385365405696;
const BLACK_R_SP: u64 = 9295429630892703744;
const BLACK_Q_SP: u64 = 1152921504606846976;
const BLACK_K_SP: u64 = 576460752303423488;

const WHITE_OCC: u64 =
      WHITE_P_SP
    | WHITE_N_SP
    | WHITE_B_SP
    | WHITE_R_SP
    | WHITE_Q_SP
    | WHITE_K_SP;

const BLACK_OCC: u64 = 
      BLACK_P_SP
    | BLACK_N_SP
    | BLACK_B_SP
    | BLACK_R_SP
    | BLACK_Q_SP
    | BLACK_K_SP;

const BOTH_OCC: u64 = WHITE_OCC | BLACK_OCC;

impl Default for BoardState {
    /// Sets starting position for all pieces.
    fn default() -> Self {
        Self{
            pieces: [[
                BitBoard::set_val(65280),
                BitBoard::set_val(66),
                BitBoard::set_val(36),
                BitBoard::set_val(129),
                BitBoard::set_val(16),
                BitBoard::set_val(8),
            ], [
                BitBoard::set_val(71776119061217280),
                BitBoard::set_val(4755801206503243776),
                BitBoard::set_val(2594073385365405696),
                BitBoard::set_val(9295429630892703744),
                BitBoard::set_val(1152921504606846976),
                BitBoard::set_val(576460752303423488),
            ]],
            crumb: Square::none(),
            rights: Rights::new(),
            occupancies: [
                BitBoard::set_val(WHITE_OCC),
                BitBoard::set_val(BLACK_OCC),
                BitBoard::set_val(BOTH_OCC),
            ],

            // tomove: Color::White,
            // w_pawn: BitBoard { bits: 65280 },
            // w_knight: BitBoard { bits: 66 },
            // w_bishop: BitBoard { bits: 36 },
            // w_rook: BitBoard { bits: 129 },
            // w_queen: BitBoard { bits: 16 },
            // w_king: BitBoard { bits: 8 },
            // b_pawn: BitBoard { bits: 71776119061217280 },
            // b_knight: BitBoard { bits: 4755801206503243776 },
            // b_bishop: BitBoard { bits: 2594073385365405696 },
            // b_rook: BitBoard { bits: 9295429630892703744 },
            // b_queen: BitBoard { bits: 1152921504606846976 },
            // b_king: BitBoard { bits: 576460752303423488 },
            // dbl_pawn: BitBoard { bits: 0 },
            // castle: CastleBool::new(),
        }
    }
}

// Zero indexed.
#[derive(Clone, Copy)]
pub(crate) struct Location {
    pub x: usize,
    pub y: usize,
}

pub(crate) struct LongNotation {
    pub string: String,
}

impl LongNotation {
    pub(crate) fn new() -> Self {
        Self { string: String::new() }
    }

    pub(crate) fn from_square(square: Square) -> Self {
        let location = location(square);

        let rank = match location.y {
            0 => '1',
            1 => '2',
            2 => '3',
            3 => '4',
            4 => '5',
            5 => '6',
            6 => '7',
            7 => '8',
            _ => 'Y',
        };

        let file = match location.x {
            7 => 'a',
            6 => 'b',
            5 => 'c',
            4 => 'd',
            3 => 'e',
            2 => 'f',
            1 => 'g',
            0 => 'h',
            _ => 'X',
        };

        Self { string: format!("{}{}", file, rank) }
    }
}

impl Location {
    pub(crate) fn square(self) -> Square {
        let out = Square::set((self.x + self.y * 8) as u8);
        if !out.check() {
            return Square::err();
        }

        out
    }

    pub(crate) fn index(self) -> usize {
        self.x + self.y * 8
    }

    /// Returns that crow flies distance between the pieces.
    pub fn distance(&self, other: &Self) -> f32 {
        // pythagorean therum: c = sqrt(a^2 + b^2)
        let a: f32 = self.x as f32 - other.x as f32;
        let b: f32 = self.y as f32 - other.y as f32;

        let c_squared = a * a + b * b;

        let c = c_squared.sqrt();

        c
    }
}

pub(crate) fn location(square: Square) -> Location {
    let x = square.bits % 8;
    let y = square.bits / 8;
    let out: Location = Location { x: x as usize, y: y as usize };
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Test location fn.
    #[test]
    fn test_location() {
        let square = Square::set(8); // a2.

        let location = location(square);

        assert_eq!(location.x, 0);
        assert_eq!(location.y, 1);

        let square_from_loc = location.square();

        assert_eq!(square_from_loc.index(), 8);
    }

    #[test]
    fn test_long_notation() {
        let square = Square::set(8); // a2.

        let LongNotation = LongNotation::from_square(square);

        assert_eq!(LongNotation.string, "a2");
    }
}

pub(crate) fn get_piece_coords(
    board: &BoardState,
    piece: PieceType,
    color: Color
) -> Vec<(u8, u8)> {
    let bitboard = board.get_bb(piece, color);

    let mut pieces = Vec::new();
    let mut bb = bitboard.bits;

    //=========================================================================
    // AI generated, verified.
    while bb != 0 {
        // Get the index of the lowest set bit (0-63)
        let square = bb.trailing_zeros() as u8;

        // Convert index to coordinates (file and rank)
        let file = square % 8;
        let rank = square / 8;
        pieces.push((file, rank));
        // Clear the lowest set bit
        bb &= bb - 1;
    }
    //=========================================================================

    pieces
}
