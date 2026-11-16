use crate::policy::{Policy, PolicyOr};
use crate::transformations::Transformer;

// PolicyOr<P1, P2> -> P1
pub struct OrLeft;
impl<P1: Policy, P2: Policy> Transformer<PolicyOr<P1, P2>> for OrLeft {
    type Target = P1;
    fn transform(self, source: PolicyOr<P1, P2>) -> P1 {
        source.into_inner().0
    }
}

// PolicyOr<P1, P2> -> P2
pub struct OrRight;
impl<P1: Policy, P2: Policy> Transformer<PolicyOr<P1, P2>> for OrRight {
    type Target = P2;
    fn transform(self, source: PolicyOr<P1, P2>) -> P2 {
        source.into_inner().1
    }
}

// PolicyOr<P1, P2> -> PolicyOr<P2, P1>
pub struct OrSwap;
impl<P1: Policy, P2: Policy> Transformer<PolicyOr<P1, P2>> for OrSwap {
    type Target = PolicyOr<P2, P1>;
    fn transform(self, source: PolicyOr<P1, P2>) -> PolicyOr<P2, P1> {
        let (p1, p2) = source.into_inner();
        PolicyOr::new(p2, p1)
    }
}

// Congruence: PolicyOr<P1, P2> -> PolicyOr<Q1, Q2> when P1 -> Q1 and P2 -> Q2.
// Tightening either side of an Or tightens the Or. Use `Same` for a side that
// stays as it is.
pub struct OrBoth<R1, R2>(pub R1, pub R2);
impl<P1: Policy, P2: Policy, R1: Transformer<P1>, R2: Transformer<P2>>
    Transformer<PolicyOr<P1, P2>> for OrBoth<R1, R2>
{
    type Target = PolicyOr<R1::Target, R2::Target>;
    fn transform(self, source: PolicyOr<P1, P2>) -> Self::Target {
        let (p1, p2) = source.into_inner();
        PolicyOr::new(self.0.transform(p1), self.1.transform(p2))
    }
}
