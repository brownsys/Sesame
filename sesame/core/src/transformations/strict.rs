use crate::policy::{NoPolicy, Policy, StrictPolicy};
use crate::transformations::Transformer;

// P1 -> StrictPolicy
// StrictPolicy allows nothing, so it is tighter than every policy.
pub struct ToStrict;
impl<P1: Policy> Transformer<P1> for ToStrict {
    type Target = StrictPolicy;
    fn transform(self, _source: P1) -> StrictPolicy {
        StrictPolicy::new()
    }
}

// NoPolicy -> P1
// NoPolicy allows everything, so every policy is tighter than it.
// Holds the policy to attach.
// PCon::new(pcon.discard_box(), policy) is equivalent but reads the value,
// which matters when the policy depends on something other than the value
// it protects (e.g. a form field whose policy comes from a sibling field).
pub struct FromNoPolicy<P1: Policy>(pub P1);
impl<P1: Policy> Transformer<NoPolicy> for FromNoPolicy<P1> {
    type Target = P1;
    fn transform(self, _source: NoPolicy) -> P1 {
        self.0
    }
}
