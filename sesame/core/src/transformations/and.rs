use crate::policy::{Policy, PolicyAnd};
use crate::transformations::Transformer;

// P1 -> PolicyAnd<P1, P2>
// Holds the policy being added.
pub struct AndAdd<P2: Policy>(pub P2);
impl<P1: Policy, P2: Policy> Transformer<P1> for AndAdd<P2> {
    type Target = PolicyAnd<P1, P2>;
    fn transform(self, source: P1) -> PolicyAnd<P1, P2> {
        PolicyAnd::new(source, self.0)
    }
}

// PolicyAnd<P1, P2> -> PolicyAnd<P2, P1>
pub struct AndSwap;
impl<P1: Policy, P2: Policy> Transformer<PolicyAnd<P1, P2>> for AndSwap {
    type Target = PolicyAnd<P2, P1>;
    fn transform(self, source: PolicyAnd<P1, P2>) -> PolicyAnd<P2, P1> {
        let (p1, p2) = source.into_inner();
        PolicyAnd::new(p2, p1)
    }
}

// PolicyAnd<P1, PolicyAnd<P2, P3>> -> PolicyAnd<P2, PolicyAnd<P1, P3>>
pub struct AndRotate;
impl<P1: Policy, P2: Policy, P3: Policy> Transformer<PolicyAnd<P1, PolicyAnd<P2, P3>>>
    for AndRotate
{
    type Target = PolicyAnd<P2, PolicyAnd<P1, P3>>;
    fn transform(self, source: PolicyAnd<P1, PolicyAnd<P2, P3>>) -> Self::Target {
        let (p1, rest) = source.into_inner();
        let (p2, p3) = rest.into_inner();
        PolicyAnd::new(p2, PolicyAnd::new(p1, p3))
    }
}

// Congruence: PolicyAnd<P1, P2> -> PolicyAnd<Q1, Q2> when P1 -> Q1 and P2 -> Q2.
// Tightening either side of an And tightens the And. Use `Same` for a side
// that stays as it is.
pub struct AndBoth<R1, R2>(pub R1, pub R2);
impl<P1: Policy, P2: Policy, R1: Transformer<P1>, R2: Transformer<P2>>
    Transformer<PolicyAnd<P1, P2>> for AndBoth<R1, R2>
{
    type Target = PolicyAnd<R1::Target, R2::Target>;
    fn transform(self, source: PolicyAnd<P1, P2>) -> Self::Target {
        let (p1, p2) = source.into_inner();
        PolicyAnd::new(self.0.transform(p1), self.1.transform(p2))
    }
}
