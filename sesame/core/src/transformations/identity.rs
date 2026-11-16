use crate::policy::Policy;
use crate::transformations::Transformer;

// P1 -> P1
// Not useful on its own: it is what lets AndBoth and OrBoth leave one side of
// a PolicyAnd or PolicyOr untouched while transforming the other.
pub struct Same;
impl<P1: Policy> Transformer<P1> for Same {
    type Target = P1;
    fn transform(self, source: P1) -> P1 {
        source
    }
}
