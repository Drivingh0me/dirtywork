mod boards;
mod magic;
mod pieces;

pub use magic::{initialize_magic, search_magic};
pub use boards::{BitBoard, BoardState, get_piece_coords};
pub use pieces::{PieceType, Color};
use crate::engine::magic::Magic;
use crate::engine::pieces::{Moov, MoovList};
use crate::engine::boards::{Square};

use crate::error::{Result, Error};

use std::cmp::{Ordering, Reverse};

// TODO: Modify GameState.
// Reduce this to a boardstate and a hashmap of previous positions and counter
// for 50 moov rule. Do not hash before pawn moov because that prooves that
// the positions is not a repeat. Reset the hashvec, 50 moov counter  and
// boards vec every time a pawn is pushed.
pub struct GameState {
    haswon: Option<Color>,
    incheck: bool,
    board: Vec<BoardState>,
}

impl GameState {
    pub(crate) fn push(&mut self, board: BoardState) {
        self.board.push(board);
    }
}

impl Default for GameState {
    fn default() -> Self {
        let mut board = Vec::<BoardState>::new();

        let mut starting_position = BoardState::default();

        board.push(starting_position);

        Self {
            haswon: Option::None,
            incheck: false,
            board: board,
        }
    }
}

const NO_MATE: i8 = i8::MIN; // This should be -128.
const MAX_DEPTH: u8 = u8::MAX; // Should be 255.

// Limit of how many top branches will be extended if memory is full.
const BRANCH_LIMIT: u8 = 7;

#[derive(Copy, Clone, PartialEq, Eq)]
struct Eval {
    depth: u8, // How many moovs ahead have been used to get eval.
    eval: i16, // Evaluation in centipawns.
    mate: i8, // How many moves till forced mate, zero is mate,
              // positive is mate for white.
}

impl Ord for Eval {
    fn cmp(&self, other: &Self) -> Ordering {
        if self.mate != NO_MATE
            || other.mate != NO_MATE {
            return self.mate.cmp(&other.mate);
        }

        other.eval.cmp(&self.eval)
    }
}

impl PartialOrd for Eval {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Eval {
    fn new(eval: i16, depth: u8) -> Self {
        Self { depth: depth, eval: eval, mate: NO_MATE }
    }

    fn update(&mut self, val: Eval) {
        if self.depth < MAX_DEPTH {
            self.depth += 1;
        }
        self.eval = val.eval;
        self.mate = val.mate;
    }
}

struct History {
    extensions: u16, // Mow many times extend has been called on this branch.
    // bits: trimmed, root.
    state: u8,
}

impl History {
    fn root() -> Self {
        Self {
            extensions: 0,
            // Set state root bit to 1.
            state: 0b0000_0010,
        }
    }
}

enum Fork {
    // If two parents lead to same child, colapse to link to same child.
    // usize is index of first child and u8 is number of children.
    Branches(usize, u8),
    Leaf(usize), // usize is the index of the leaf's boardstate.
}

struct Branch {
    moov: Moov, // The moov that made this branch.
    children: Fork,
    turn: Color,
    ancestry: History,
    eval: Eval,
}

impl Branch {
    fn new(leaf: &BoardState, eval: &mut Eval, magic: &Magic) -> Self {
        let moovs = pieces::legal_moovs(leaf, magic);

        // Bubble up the top eval.
        eval.update(evaluate_pos(leaf, magic));
        let depth = eval.depth;

        // for i in 0..moovs.len() {
        //     ratings.push(Rating::new(i as usize, depth));
        // }

        Self {
            moov: moov,
            // A new branch is always one away from a leaf.
            children: Fork::Leaf(*leaf),
            turn: leaf.turn(),
        }
    }

    fn build(
        moov: Moov,
        leaf: usize,
        turn: Color,
        acestry: History,
        eval: Eval
    ) -> Self {
        Self {
            //
        }
    }

    fn extend(&mut self, magic: &Magic) -> Eval {
        match &mut self.children {
            Fork::Branches(branches) => {
                // Extend top branches.
                // If root or seed, extend all branches.
                // If memory not full, extend all branches.
                // If memory full, only extend top limit branches.
                let last = branches.len().min(BRANCH_LIMIT as usize);

                let top_branches = 0..last;
                for branch in top_branches {
                    let mut val = branches.get_mut(branch).extend(magic);

                    if val > self.top_fork {
                        self.top_fork = val;
                    }

                    if val < self.bottom_fork {
                        self.bottom_fork = val;
                    }
                }
            },
            Fork::Leaf(leaf) => {
                // Create new branches and rank them.
                // Get moovList of all legal moovs.
                let moovs = leaf.moovs();
                let moov_count = moovs.len();
                let mut child_branches: Vec<usize> = Vec::
                    with_capacity(moov_count as usize);

                // If a branch matches a previously created branch,
                // Match the branch (children) to converge branches.

                for branch_moov in 0..moov_count {
                    let index = append_branch(
                        branches,
                        moovs[branch_moov]
                    );
                    child_branches.push(index);
                }
                self.children = Fork::Branches(child_branches);
            },
        }
        sort_branches(&mut self.children[start..end], self.turn);

        self.top_fork
    }

    /// Store state in acestry and free children.
    fn prune(mut self, space: usize) {
        // Store current info in ancestry and free all children.
    }
}

struct Tree {
    // Memory in MB.
    max_memory: usize,
    // Branches are filled contiguously.
    // Once full, the lowest branches are pruned and the space is replaced
    // by a branch of equal or smaller size (multiple branches may need to
    // be pruned).
    // Once 80% of branches are empty type, branches are compacted to
    // a contiguous state again and new branches can be simple appended.
    branches: Vec<Branch>,
    // Leaf BoardStates are filled contiguously and are arbitrarily
    // replaced as necessary.
    leafs: Vec<BoardState>,
    // Hold state, if memory is full, if search cannot proceed.
    // bits: full,.
    state: u8,
    // The first children moovs of branches and leafs cannot be pruned
    // because they are the roots.
    // The roots are ranked in branches just like other branches.
    children: u8,
    seed: BoardState,
    eval: Eval,
}

impl Tree {
    /// Forms a new tree from a seed BoardState.
    fn establish(
        board: BoardState,
        magic: &Magic,
        memory: usize
    ) -> Self {
        // Use this to keep memory of branches and how search proceeds.
        let branch_size = std::mem::size_of::<Branch>();
        let leaf_size = std::mem::size_of::<BoardState>();

        // branches and leafs should both scale the same, since
        // x^n scales the same as the polynomial x^n + x^n-1 + x^n-2...
        // Assume that there are the same number of leafs and branches
        // at a given point.
        let size = branch_size + leaf_size;
        let count = memory * 1_000_000 / size;

        // These are large, maybe make multiple smaller ones, which
        // may also help with multithreading.
        let branches = Vec::<Branch>::with_capacity(count);
        let leafs = Vec::<BitBoard>::with_capacity(count);

        // Make all of the roots from seed.
        let roots_moovs = pieces::legal_moovs(&board, &magic);
        let children = roots_moovs.len();

        // Determine color of turn for roots.
        let turn = board.turn().next();

        for i in 0..children as usize {
            let root_leaf = ;
            let ancestry = History::root();
            let moov = roots_moovs.get(i);

            let root_branch = Branch::build(
                //
            );

            branches.push(root_branch);
            leafs.push(root_leaf);
        }

        // Sort all of the roots.
        sort_branches(&mut branches[0..children as usize], turn);

        let eval = branches
            .get(0)
            .expect("at least one moov can be made")
            .eval;

        Self {
            max_memory: memory,
            branches: branches,
            leafs: leafs,
            state: state,
            children: children,
            seed: board,
            eval: eval,
        }
    }

    /// Extends the search tree deeper.
    fn extend(&mut self, magic: &Magic) {
        //
    }

    // Checks if the tree has filled the memory it alocated.
    fn full(&self) -> bool {
        (self.state & 0b000_0001) == 1
    }

    /// Set the state of fill for tree memeory.
    fn set_full(&mut self, state: bool) {
        if state {
            self.state |= 0b0000_0001;
        } else {
            self.state &= 0;
        }
    }

    // Return the top moov and eval of the position.
    fn top_moov(&self) -> (Moov, Eval) {
        let top = self.branches.get(0).expect("has to be at least one moov");
        (top.moov, top.eval)
    }
}

// Need to make this continuously return according to UCI standard, and can
// stop. Make it return depth, score, etc  that can be parsed to
// form a UCI standard stdout through UI.
pub fn analysis(
    state: &GameState,
    memory: usize,
    debug: bool,
    magic: &Magic,
) -> Result<(BoardState, f32)> {
    if debug {
        println!("thinking...");
    }

    let board_state = state
        .board
        .last()
        .expect("There should always be a last boardstate in gamestate");

    // Establish whole tree from seed.
    let tree = Tree::establish(&board_state, &magic, &memory);

    // Extend branches while memory lasts and not told to stop.
    loop {
        if tree.full() {
            break;
        }
        tree.extend(&magic);
    }

    let (top_moov, eval) = tree.top_moov();

    let best_moov = board_state.from_moov(top_moov);

    if debug {
        println!(tree.ratings_string());
    }

    Ok((best_moov, eval))
}

/// Sorts the branch slice by eval with best moov for active color first.
fn sort_branches(branches: &mut [Branch], turn: Color) {
    match turn {
        Color::White => branches.sort_by_key(|b| b.eval),
        Color::Black => branches.sort_by_key(|b| Reverse(b.eval)),
    }
}

// Static evaluation.
// TODO: See if this can be updateable by single moov to change state.
// This may allow for faster compute.
// TODO: Add checkmate knowledge.
// This also neds to know how to determine if mate is escapable to
// calculate mate in x, or break out of mate eval.
fn evaluate_pos(state: &BoardState, magic: &Magic) -> Eval {
    let material_weight: f32 = 0.5;
    let control_weight: f32 = 0.3;
    let agro_weight: f32 = 0.2;

    let material = count_material(&state);
    let control = measure_control(&state, &magic);
    let agro = pieces::aggression(&state);

    let val = (material_weight * material +
        control_weight * control +
        agro_weight * agro);

    let out = Eval::new((val * 100.0) as i16, 0);

    out
}

fn count_material(state: &BoardState) -> f32 {
    let p: f32 = state.get_bb(
        PieceType::Pawn, Color::White).how_many() as f32
        - state.get_bb(
        PieceType::Pawn, Color::Black).how_many() as f32;

    let n: f32 = state.get_bb(
        PieceType::Knight, Color::White).how_many() as f32
        - state.get_bb(
        PieceType::Knight, Color::Black).how_many() as f32;

    let b: f32 = state.get_bb(
        PieceType::Bishop, Color::White).how_many() as f32
        - state.get_bb(
        PieceType::Bishop, Color::Black).how_many() as f32;

    let r: f32 = state.get_bb(
        PieceType::Rook, Color::White).how_many() as f32
        - state.get_bb(
        PieceType::Rook, Color::Black).how_many() as f32;

    let q: f32 = state.get_bb(
        PieceType::Queen, Color::White).how_many() as f32
        - state.get_bb(
        PieceType::Queen, Color::Black).how_many() as f32;

    let k: f32 = state.get_bb(
        PieceType::King, Color::White).how_many() as f32
        - state.get_bb(
        PieceType::King, Color::Black).how_many() as f32;

    1.0 * p + 3.0 * n + 3.0 * b + 5.0 * r + 9.0 * q + 1000.0 * k
}

fn measure_control(state: &BoardState, magic: &Magic) -> f32 {
    // Form a movemap for all 64 positions and xor the current map.
    let mut exp_state = *state;

    exp_state.set_turn(Color::White);

    let white_moovs = pieces::legal_moovs(
        &exp_state,
        &magic
    );

    let white_control = white_moovs.len() as f32;

    exp_state.set_turn(Color::White);

    let black_moovs = pieces::legal_moovs(
        &exp_state,
        &magic
    );

    let black_control = black_moovs.len() as f32;

    white_control / black_control
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_measure_control() {
    }
}
