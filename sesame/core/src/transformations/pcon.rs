use crate::pcon::PCon;
use crate::policy::Policy;
use crate::transformations::Transformer;

// PCon<T, P1> -> PCon<T, P2> when P2 is tighter than P1.
// The data is moved over as is, and never exposed.
impl<T, P: Policy> PCon<T, P> {
    pub fn transform<R: Transformer<P>>(self, rule: R) -> PCon<T, R::Target> {
        let (t, p) = self.consume();
        PCon::new(t, rule.transform(p))
    }
}
