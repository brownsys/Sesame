mod and;
mod identity;
mod or;
mod pcon;
mod strict;
mod then;
mod traits;

pub use and::*;
pub use identity::*;
pub use or::*;
pub use strict::*;
pub use then::*;
pub use traits::*;

#[cfg(test)]
mod tests {
    use crate::context::UnprotectedContext;
    use crate::pcon::PCon;
    use crate::policy::{
        NoPolicy, Policy, PolicyAnd, PolicyOr, Reason, SimplePolicy, StrictPolicy,
    };
    use crate::transformations::{
        AndAdd, AndBoth, AndRotate, AndSwap, FromNoPolicy, OrBoth, OrLeft, OrRight, OrSwap, Same,
        Then, ToStrict, Transformer,
    };

    // Allows a single user.
    #[derive(Clone)]
    struct Owner(&'static str);
    impl SimplePolicy for Owner {
        fn simple_name(&self) -> String {
            format!("Owner({})", self.0)
        }
        fn simple_check(&self, context: &UnprotectedContext, _reason: Reason<'_>) -> bool {
            self.0 == context.downcast_ref::<String>().unwrap()
        }
        fn simple_join_direct(&mut self, _other: &mut Self) {}
    }

    // Allows only admins: a different policy type than Owner.
    #[derive(Clone)]
    struct Admin;
    impl SimplePolicy for Admin {
        fn simple_name(&self) -> String {
            String::from("Admin")
        }
        fn simple_check(&self, context: &UnprotectedContext, _reason: Reason<'_>) -> bool {
            context.downcast_ref::<String>().unwrap() == "admin"
        }
        fn simple_join_direct(&mut self, _other: &mut Self) {}
    }

    // Allows nobody: tighter than Admin.
    #[derive(Clone)]
    struct RootOnly;
    impl SimplePolicy for RootOnly {
        fn simple_name(&self) -> String {
            String::from("RootOnly")
        }
        fn simple_check(&self, _context: &UnprotectedContext, _reason: Reason<'_>) -> bool {
            false
        }
        fn simple_join_direct(&mut self, _other: &mut Self) {}
    }

    // An application-defined transformer: Admin -> RootOnly.
    struct AdminToRoot;
    impl Transformer<Admin> for AdminToRoot {
        type Target = RootOnly;
        fn transform(self, _source: Admin) -> RootOnly {
            RootOnly
        }
    }

    fn allows<P: Policy>(pcon: &PCon<u32, P>, user: &str) -> bool {
        let context = UnprotectedContext::test(String::from(user));
        pcon.policy().check(&context, Reason::Custom(&Box::new(())))
    }

    #[test]
    fn or_to_either_side() {
        let or = || PCon::new(1u32, PolicyOr::new(Owner("alice"), Admin));
        assert!(allows(&or(), "alice"));
        assert!(allows(&or(), "admin"));

        let left: PCon<u32, Owner> = or().transform(OrLeft);
        assert!(allows(&left, "alice"));
        assert!(!allows(&left, "admin"));

        let right: PCon<u32, Admin> = or().transform(OrRight);
        assert!(!allows(&right, "alice"));
        assert!(allows(&right, "admin"));
    }

    #[test]
    fn or_same_type() {
        let or = || PCon::new(1u32, PolicyOr::new(Owner("alice"), Owner("bob")));
        let left = or().transform(OrLeft);
        assert!(allows(&left, "alice"));
        assert!(!allows(&left, "bob"));
        let right = or().transform(OrRight);
        assert!(!allows(&right, "alice"));
        assert!(allows(&right, "bob"));
    }

    #[test]
    fn or_swap() {
        let or = PCon::new(1u32, PolicyOr::new(Owner("alice"), Admin));
        let swapped: PCon<u32, PolicyOr<Admin, Owner>> = or.transform(OrSwap);
        assert!(allows(&swapped, "alice"));
        assert!(allows(&swapped, "admin"));
        assert!(!allows(&swapped, "bob"));
    }

    #[test]
    fn and_add() {
        let pcon = PCon::new(1u32, PolicyOr::new(Owner("alice"), Admin));
        let both: PCon<u32, PolicyAnd<PolicyOr<Owner, Admin>, Owner>> =
            pcon.transform(AndAdd(Owner("alice")));
        assert!(allows(&both, "alice"));
        assert!(!allows(&both, "admin"));
    }

    #[test]
    fn and_swap_and_rotate() {
        let pcon = PCon::new(
            1u32,
            PolicyAnd::new(Owner("alice"), PolicyAnd::new(Admin, NoPolicy {})),
        );
        let rotated: PCon<u32, PolicyAnd<Admin, PolicyAnd<Owner, NoPolicy>>> =
            pcon.transform(AndRotate);
        assert_eq!(rotated.policy().policy2().policy1().0, "alice");

        let swapped: PCon<u32, PolicyAnd<PolicyAnd<Owner, NoPolicy>, Admin>> =
            rotated.transform(AndSwap);
        assert_eq!(swapped.policy().policy1().policy1().0, "alice");
        assert!(!allows(&swapped, "alice"));
        assert!(!allows(&swapped, "admin"));
    }

    #[test]
    fn anything_to_strict() {
        let pcon = PCon::new(1u32, Owner("alice"));
        assert!(allows(&pcon, "alice"));
        let strict: PCon<u32, StrictPolicy> = pcon.transform(ToStrict);
        assert!(!allows(&strict, "alice"));
    }

    #[test]
    fn no_policy_to_anything() {
        let pcon = PCon::new(1u32, NoPolicy {});
        assert!(allows(&pcon, "bob"));
        let owned: PCon<u32, Owner> = pcon.transform(FromNoPolicy(Owner("alice")));
        assert!(allows(&owned, "alice"));
        assert!(!allows(&owned, "bob"));
    }

    #[test]
    fn application_defined() {
        let pcon = PCon::new(1u32, Admin);
        assert!(allows(&pcon, "admin"));
        let root: PCon<u32, RootOnly> = pcon.transform(AdminToRoot);
        assert!(!allows(&root, "admin"));
    }

    #[test]
    fn data_is_preserved() {
        let pcon = PCon::new(42u32, PolicyOr::new(NoPolicy {}, Owner("alice")));
        let pcon: PCon<u32, NoPolicy> = pcon.transform(OrSwap).transform(OrRight);
        assert_eq!(pcon.discard_box(), 42u32);
    }

    #[test]
    fn congruence_one_side() {
        // Tighten the left side of an And, leave the right side alone.
        let pcon = PCon::new(1u32, PolicyAnd::new(PolicyOr::new(Owner("alice"), Admin), Admin));
        let pcon: PCon<u32, PolicyAnd<Owner, Admin>> = pcon.transform(AndBoth(OrLeft, Same));
        assert_eq!(pcon.policy().policy1().0, "alice");

        // Same on the right side of an Or, using an application-defined transformer.
        let pcon = PCon::new(1u32, PolicyOr::new(Owner("alice"), Admin));
        assert!(allows(&pcon, "admin"));
        let pcon: PCon<u32, PolicyOr<Owner, RootOnly>> = pcon.transform(OrBoth(Same, AdminToRoot));
        assert!(allows(&pcon, "alice"));
        assert!(!allows(&pcon, "admin"));
    }

    #[test]
    fn congruence_nested() {
        // Two levels down: And<Owner, Or<Owner, Admin>> -> And<Owner, Or<Owner, RootOnly>>.
        let pcon = PCon::new(
            1u32,
            PolicyAnd::new(Owner("alice"), PolicyOr::new(Owner("bob"), Admin)),
        );
        let pcon: PCon<u32, PolicyAnd<Owner, PolicyOr<Owner, RootOnly>>> =
            pcon.transform(AndBoth(Same, OrBoth(Same, AdminToRoot)));
        assert_eq!(pcon.policy().policy2().policy1().0, "bob");
    }

    #[test]
    fn congruence_with_arguments() {
        // Add a policy on one side of an Or: the inner transformer carries it.
        let pcon = PCon::new(1u32, PolicyOr::new(Owner("alice"), Admin));
        let pcon: PCon<u32, PolicyOr<Owner, PolicyAnd<Admin, Owner>>> =
            pcon.transform(OrBoth(Same, AndAdd(Owner("bob"))));
        assert!(allows(&pcon, "alice"));
        assert!(!allows(&pcon, "admin"));
        assert_eq!(pcon.policy().policy2().policy2().0, "bob");
    }

    #[test]
    fn then() {
        // Or<Owner, Admin> -> Admin -> RootOnly -> And<RootOnly, Owner>.
        let pcon = PCon::new(1u32, PolicyOr::new(Owner("alice"), Admin));
        let rule = Then(OrRight, Then(AdminToRoot, AndAdd(Owner("bob"))));
        let pcon: PCon<u32, PolicyAnd<RootOnly, Owner>> = pcon.transform(rule);
        assert_eq!(pcon.policy().policy2().0, "bob");
        assert!(!allows(&pcon, "admin"));
    }

    // Transformers work in generic code, both applied and passed around.
    fn generic_left<A: Policy, B: Policy>(pcon: PCon<u32, PolicyOr<A, B>>) -> PCon<u32, A> {
        pcon.transform(OrLeft)
    }
    fn generic_apply<P: Policy, R: Transformer<P>>(
        pcon: PCon<u32, P>,
        rule: R,
    ) -> PCon<u32, PolicyAnd<R::Target, StrictPolicy>> {
        pcon.transform(Then(rule, AndAdd(StrictPolicy::new())))
    }

    #[test]
    fn generic_code() {
        let left = generic_left(PCon::new(1u32, PolicyOr::new(Owner("alice"), Admin)));
        assert!(allows(&left, "alice"));
        assert!(!allows(&left, "admin"));

        let pcon = generic_apply(PCon::new(1u32, Admin), AdminToRoot);
        let _: &RootOnly = pcon.policy().policy1();
        assert!(!allows(&pcon, "admin"));
    }
}
