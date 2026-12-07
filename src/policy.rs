//! The Uniform Random Policy (ADR-0020, ADR-0059): a caller of the engine that picks Actions,
//! not part of executing them.
//!
//! The policy owns a generator of its own and takes no GameState: it chooses over a slice of
//! Legal Actions that the caller lists in Listing Order. No transition reads it, and it never
//! reads or advances the GameState's Random State.

use std::num::NonZeroU64;

use crate::random::{RandomState, Seed};

/// The constant the policy's generator is derived with: the policy draws from
/// `RandomState::from_seed(Seed(seed.0 ^ POLICY_STREAM))`, a stream separate from the Random
/// State inside the GameState, which the Game creation seeds with `seed` itself. The policy
/// therefore never reads or advances the GameState's Random State.
pub const POLICY_STREAM: u64 = 0x706f_6c69_6379_5f31;

/// Picks one Legal Action uniformly, with a generator of its own.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UniformRandomPolicy {
    random: RandomState,
}

impl UniformRandomPolicy {
    /// The policy of the Game created from `seed`:
    /// `RandomState::from_seed(Seed(seed.0 ^ POLICY_STREAM))`.
    pub fn for_seed(seed: Seed) -> UniformRandomPolicy {
        UniformRandomPolicy {
            random: RandomState::from_seed(Seed(seed.0 ^ POLICY_STREAM)),
        }
    }

    /// Index `next_below(len)` of `legal_actions`, which the caller lists in Listing Order.
    /// `None` for an empty listing, and then nothing is drawn: the stream does not advance. A
    /// listing of one Action still draws.
    pub fn choose<'a, A>(&mut self, legal_actions: &'a [A]) -> Option<&'a A> {
        let bound = u64::try_from(legal_actions.len())
            .ok()
            .and_then(NonZeroU64::new)?;
        let index = usize::try_from(self.random.next_below(bound)).ok()?;
        legal_actions.get(index)
    }
}
