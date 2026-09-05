//! Validation state, ported from `src/validators/validation_state.rs`.

use ahash::AHashSet;

use crate::error::InputKind;

/// Mirror of `Exactness` — the union-quality metric. Higher is better.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Exactness {
    Lax,
    Strict,
    Exact,
}

/// Mirror of `RecursionState` — cycle detection keyed by
/// `(validator pointer, input value pointer)`.
#[derive(Default)]
pub struct RecursionState {
    seen: AHashSet<(usize, usize)>,
}

impl RecursionState {
    /// Returns `false` if the (node, input) pair was already on the stack,
    /// i.e. a recursion loop — the caller must raise `RecursionLoop`.
    pub fn try_enter(&mut self, node_id: usize, input_id: usize) -> bool {
        self.seen.insert((node_id, input_id))
    }

    pub fn exit(&mut self, node_id: usize, input_id: usize) {
        self.seen.remove(&(node_id, input_id));
    }
}

/// Per-validation state — mirrors `ValidationState` with the Python-only
/// fields (`data`, `self_instance`, `allow_partial`, string caching) removed.
pub struct ValidationState {
    /// Which input model the top-level validation started from; selects the
    /// error message templates exactly like `InputType` does upstream.
    pub input_kind: InputKind,
    /// Runtime override of strictness from the `strict=` validate argument.
    pub strict: Option<bool>,
    /// Set (floored) as validators consume/coerce the input.
    pub exactness: Option<Exactness>,
    /// Tie-breaking metric for smart unions — how many typed-dict fields matched.
    pub fields_set_count: Option<usize>,
    pub recursion: RecursionState,
}

impl ValidationState {
    pub fn new(input_kind: InputKind) -> Self {
        Self {
            input_kind,
            strict: None,
            exactness: None,
            fields_set_count: None,
            recursion: RecursionState::default(),
        }
    }

    pub fn strict_or(&self, default: bool) -> bool {
        self.strict.unwrap_or(default)
    }

    /// Mirror of `ValidationState::floor_exactness` — keeps the lower of the
    /// current exactness and the given one.
    pub fn floor_exactness(&mut self, exactness: Exactness) {
        match self.exactness {
            None | Some(Exactness::Lax) => {}
            Some(Exactness::Strict) => {
                if exactness == Exactness::Lax {
                    self.exactness = Some(Exactness::Lax);
                }
            }
            Some(Exactness::Exact) => self.exactness = Some(exactness),
        }
    }

    /// Mirror of `ValidationState::add_fields_set`.
    pub fn add_fields_set(&mut self, fields_set_count: usize) {
        *self.fields_set_count.get_or_insert(0) += fields_set_count;
    }
}

/// The result of a successful input coercion: the value plus the exactness it
/// was obtained with. Mirrors `ValidationMatch<T>` in `input/return_enums.rs`.
pub struct ValidationMatch<T> {
    pub value: T,
    pub exactness: Exactness,
}

impl<T> ValidationMatch<T> {
    pub fn exact(value: T) -> Self {
        Self {
            value,
            exactness: Exactness::Exact,
        }
    }

    pub fn strict(value: T) -> Self {
        Self {
            value,
            exactness: Exactness::Strict,
        }
    }

    pub fn lax(value: T) -> Self {
        Self {
            value,
            exactness: Exactness::Lax,
        }
    }

    /// Record the match's exactness into the state (mirrors `unpack(state)`).
    pub fn unpack(self, state: &mut ValidationState) -> T {
        state.floor_exactness(self.exactness);
        self.value
    }
}
