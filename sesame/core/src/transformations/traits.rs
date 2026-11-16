use crate::policy::Policy;

// A rule for transforming a policy of type `Source` into a tighter policy.
//
// "Tighter" means that the target allows nothing that the source forbids: for
// every context and reason, if the target's check passes then the source's
// check passes as well. Sesame does not (and cannot) verify this. Implementing
// this trait asserts it, so every implementation outside of Sesame is
// something a reviewer must look at.
//
// A transformer is a value: it is passed to PCon::transform, and it holds
// whatever the transformation needs beyond the source policy itself, e.g. the
// policy that AndAdd adds. The target type is determined by the transformer
// and the source, so callers name the rule and the compiler works out what it
// produces.
//
// Transformers compose: AndBoth and OrBoth apply a transformer to each side
// of a PolicyAnd or PolicyOr, and Then applies two transformers in sequence.
pub trait Transformer<Source: Policy> {
    type Target: Policy;
    fn transform(self, source: Source) -> Self::Target;
}
