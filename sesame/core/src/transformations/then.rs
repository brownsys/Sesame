use crate::policy::Policy;
use crate::transformations::Transformer;

// Transitivity: P1 -> P3 when P1 -> P2 and P2 -> P3.
// Applies the first transformer, then the second to its result.
pub struct Then<R1, R2>(pub R1, pub R2);
impl<P1: Policy, R1: Transformer<P1>, R2: Transformer<R1::Target>> Transformer<P1>
    for Then<R1, R2>
{
    type Target = R2::Target;
    fn transform(self, source: P1) -> Self::Target {
        self.1.transform(self.0.transform(source))
    }
}
