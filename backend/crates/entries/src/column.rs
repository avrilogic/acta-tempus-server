//! A text column with a closed set of names.

use acta_platform::db::{BoxDynError, Database, Decode, Type};
use serde::de::DeserializeOwned;
use serde::de::value::{Error as Unknown, StrDeserializer};
use serde::{Deserialize, Serialize};

/// `T` as the table names it, e.g. `Named<RunState>` for `running`. The enums
/// live in the rules, which know no database.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Named<T>(pub T);

impl<T, D: Database> Type<D> for Named<T>
where
    str: Type<D>,
{
    fn type_info() -> D::TypeInfo {
        str::type_info()
    }
    fn compatible(ty: &D::TypeInfo) -> bool {
        str::compatible(ty)
    }
}

impl<'r, T: DeserializeOwned, D: Database> Decode<'r, D> for Named<T>
where
    &'r str: Decode<'r, D>,
{
    fn decode(value: D::ValueRef<'r>) -> Result<Self, BoxDynError> {
        let name = <&str>::decode(value)?;
        Ok(Self(T::deserialize(StrDeserializer::<Unknown>::new(name))?))
    }
}
