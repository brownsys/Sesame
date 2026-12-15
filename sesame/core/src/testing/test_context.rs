#[cfg(any(test, feature = "testing"))]
use crate::context::{Context, UnprotectedContext};
use crate::pcon::PCon;
use crate::policy::{AnyPolicyDyn, NoPolicy};
use crate::sesame_type::r#type::SesameTypeOut;
use crate::{SesameType, SesameTypeEnum};
use std::any::Any;

#[derive(Clone)]
pub struct TestContextData<T: Send + Any>(PCon<T, NoPolicy>);

impl<T: Send + Any> TestContextData<T> {
    pub fn new(t: T) -> Self {
        Self(PCon::new(t, NoPolicy {}))
    }
}

#[doc = "Library implementation of SesameTypeOut. Do not copy this docstring!"]
impl<T: Send + Any> SesameTypeOut for TestContextData<T> {
    type Out = T;
}

#[doc = "Library implementation of SesameType. Do not copy this docstring!"]
impl<T: Send + Any> SesameType for TestContextData<T> {
    fn to_enum(self) -> SesameTypeEnum {
        SesameTypeEnum::PCon(self.0.into_any_no_clone())
    }
    fn from_enum(e: SesameTypeEnum) -> Result<Self, ()> {
        if let SesameTypeEnum::Value(t) = e {
            return match t.downcast() {
                Ok(t) => Ok(*t),
                Err(_) => Err(()),
            };
        }
        Err(())
    }
    fn out_from_enum(e: SesameTypeEnum<dyn Any, dyn AnyPolicyDyn>) -> Result<Self::Out, ()> {
        if let SesameTypeEnum::Value(t) = e {
            return match t.downcast() {
                Ok(t) => Ok(*t),
                Err(_) => Err(()),
            };
        }
        Err(())
    }
}

// A context for any data, so tests only.
#[cfg(any(test, feature = "testing"))]
impl<T: Send + Any> Context<TestContextData<T>> {
    pub fn test(t: T) -> Context<TestContextData<T>> {
        Context::new(String::from(""), TestContextData::new(t))
    }
}
#[cfg(any(test, feature = "testing"))]
impl UnprotectedContext {
    pub fn test<T: Send + Any>(t: T) -> UnprotectedContext {
        UnprotectedContext::from(Context::test(t))
    }
}
