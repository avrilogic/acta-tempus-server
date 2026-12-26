//! What can be bound to a statement, and how each database gets it. A list is an
//! array on PostgreSQL and a JSON text on SQLite, where `json_each` reads it.

use serde::{Deserialize, Deserializer, Serialize};
use sqlx::encode::IsNull;
use sqlx::error::BoxDynError;
use sqlx::postgres::{PgArgumentBuffer, PgArguments, PgHasArrayType, PgTypeInfo, PgValueRef};
use sqlx::sqlite::{SqliteArguments, SqliteArgumentsBuffer, SqliteTypeInfo, SqliteValueRef};
use sqlx::types::Json;
use sqlx::{Arguments, Decode, Encode, Postgres, Sqlite, Type};
use time::OffsetDateTime;

use crate::zone::Midnight;

#[derive(Clone, Debug)]
pub enum Value {
    Bool(Option<bool>),
    Int(Option<i32>),
    Long(Option<i64>),
    Double(Option<f64>),
    Text(Option<String>),
    Midnight(Option<Midnight>),
    Json(Option<serde_json::Value>),
    Bools(Option<Vec<bool>>),
    Ints(Option<Vec<i32>>),
    Longs(Option<Vec<i64>>),
    Texts(Option<Vec<Option<String>>>),
    Midnights(Option<Vec<Midnight>>),
}

type Bound<T> = Result<T, BoxDynError>;

/// Something that can be bound. `none` is what a missing one is: PostgreSQL
/// wants to know the type of a null, too.
pub trait ToValue {
    fn value(self) -> Bound<Value>;
    fn none() -> Value;
}

macro_rules! scalar {
    ($($t:ty => $kind:ident, $list:ident, $item:expr;)*) => {$(
        impl ToValue for $t {
            fn value(self) -> Bound<Value> {
                Ok(Value::$kind(Some(self.into())))
            }
            fn none() -> Value {
                Value::$kind(None)
            }
        }
        impl ToValue for Vec<$t> {
            fn value(self) -> Bound<Value> {
                Ok(Value::$list(Some(self.into_iter().map($item).collect())))
            }
            fn none() -> Value {
                Value::$list(None)
            }
        }
        impl ToValue for &[$t] {
            fn value(self) -> Bound<Value> {
                self.to_vec().value()
            }
            fn none() -> Value {
                Value::$list(None)
            }
        }
    )*};
}

scalar! {
    bool => Bool, Bools, |v| v;
    i32 => Int, Ints, |v| v;
    i64 => Long, Longs, |v| v;
    Midnight => Midnight, Midnights, |v| v;
    String => Text, Texts, Some;
    &str => Text, Texts, |v: &str| Some(v.to_owned());
}

impl ToValue for f64 {
    fn value(self) -> Bound<Value> {
        Ok(Value::Double(Some(self)))
    }
    fn none() -> Value {
        Value::Double(None)
    }
}

impl ToValue for Vec<Option<String>> {
    fn value(self) -> Bound<Value> {
        Ok(Value::Texts(Some(self)))
    }
    fn none() -> Value {
        Value::Texts(None)
    }
}

impl ToValue for Vec<Option<&str>> {
    fn value(self) -> Bound<Value> {
        Ok(Value::Texts(Some(self.into_iter().map(|v| v.map(str::to_owned)).collect())))
    }
    fn none() -> Value {
        Value::Texts(None)
    }
}

impl<T: Serialize> ToValue for Json<T> {
    fn value(self) -> Bound<Value> {
        Ok(Value::Json(Some(serde_json::to_value(self.0)?)))
    }
    fn none() -> Value {
        Value::Json(None)
    }
}

impl ToValue for serde_json::Value {
    fn value(self) -> Bound<Value> {
        Ok(Value::Json(Some(self)))
    }
    fn none() -> Value {
        Value::Json(None)
    }
}

impl<T: ToValue> ToValue for Option<T> {
    fn value(self) -> Bound<Value> {
        self.map_or_else(|| Ok(T::none()), T::value)
    }
    fn none() -> Value {
        T::none()
    }
}

impl<T: ToValue + Clone> ToValue for &T {
    fn value(self) -> Bound<Value> {
        self.clone().value()
    }
    fn none() -> Value {
        T::none()
    }
}

pub fn to_postgres(values: Vec<Value>) -> Bound<PgArguments> {
    let mut args = PgArguments::default();
    for value in values {
        match value {
            Value::Bool(v) => args.add(v),
            Value::Int(v) => args.add(v),
            Value::Long(v) => args.add(v),
            Value::Double(v) => args.add(v),
            Value::Text(v) => args.add(v),
            Value::Midnight(v) => args.add(v),
            Value::Json(v) => args.add(v.map(Json)),
            Value::Bools(v) => args.add(v),
            Value::Ints(v) => args.add(v),
            Value::Longs(v) => args.add(v),
            Value::Texts(v) => args.add(v),
            Value::Midnights(v) => args.add(v),
        }?;
    }
    Ok(args)
}

pub fn to_sqlite(values: Vec<Value>) -> Bound<SqliteArguments> {
    fn list<T: Serialize>(items: Option<Vec<T>>) -> Bound<Option<String>> {
        Ok(items.map(|v| serde_json::to_string(&v)).transpose()?)
    }
    let mut args = SqliteArguments::default();
    for value in values {
        match value {
            Value::Bool(v) => args.add(v),
            Value::Int(v) => args.add(v),
            Value::Long(v) => args.add(v),
            Value::Double(v) => args.add(v),
            Value::Text(v) => args.add(v),
            Value::Midnight(v) => args.add(v),
            Value::Json(v) => args.add(v.map(Json)),
            Value::Bools(v) => args.add(list(v)?),
            Value::Ints(v) => args.add(list(v)?),
            Value::Longs(v) => args.add(list(v)?),
            Value::Texts(v) => args.add(list(v)?),
            Value::Midnights(v) => args.add(list(v.map(|v| v.into_iter().map(|m| m.0).collect()))?),
        }?;
    }
    Ok(args)
}

// ── Rows inside a JSON column ────────────────────────────────────────────────

/// A `boolean` in JSON a statement made: SQLite writes 0 and 1.
pub fn flag<'de, D: Deserializer<'de>>(value: D) -> Result<bool, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Flag {
        Bool(bool),
        Int(i64),
    }
    Ok(match Flag::deserialize(value)? {
        Flag::Bool(flag) => flag,
        Flag::Int(n) => n != 0,
    })
}

/// In JSON a day is `2026-12-24T23:00:00+00:00`, on SQLite its number.
impl<'de> Deserialize<'de> for Midnight {
    fn deserialize<D: Deserializer<'de>>(value: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(untagged)]
        enum Day {
            Ms(i64),
            Instant(jiff::Timestamp),
        }
        Ok(Midnight(match Day::deserialize(value)? {
            Day::Ms(ms) => ms,
            Day::Instant(at) => at.as_millisecond(),
        }))
    }
}

// ── A day in the tables ──────────────────────────────────────────────────────
// `timestamptz` on PostgreSQL, epoch milliseconds on SQLite.

impl Type<Postgres> for Midnight {
    fn type_info() -> PgTypeInfo {
        <OffsetDateTime as Type<Postgres>>::type_info()
    }
}

impl Encode<'_, Postgres> for Midnight {
    fn encode_by_ref(&self, buf: &mut PgArgumentBuffer) -> Bound<IsNull> {
        let t = OffsetDateTime::from_unix_timestamp_nanos(i128::from(self.0) * 1_000_000)?;
        <OffsetDateTime as Encode<Postgres>>::encode_by_ref(&t, buf)
    }
}

impl Decode<'_, Postgres> for Midnight {
    fn decode(value: PgValueRef<'_>) -> Bound<Self> {
        let t = <OffsetDateTime as Decode<Postgres>>::decode(value)?;
        Ok(Midnight(i64::try_from(t.unix_timestamp_nanos().div_euclid(1_000_000))?))
    }
}

impl PgHasArrayType for Midnight {
    fn array_type_info() -> PgTypeInfo {
        <OffsetDateTime as PgHasArrayType>::array_type_info()
    }
}

impl Type<Sqlite> for Midnight {
    fn type_info() -> SqliteTypeInfo {
        <i64 as Type<Sqlite>>::type_info()
    }
    fn compatible(ty: &SqliteTypeInfo) -> bool {
        <i64 as Type<Sqlite>>::compatible(ty)
    }
}

impl Encode<'_, Sqlite> for Midnight {
    fn encode_by_ref(&self, buf: &mut SqliteArgumentsBuffer) -> Bound<IsNull> {
        <i64 as Encode<Sqlite>>::encode_by_ref(&self.0, buf)
    }
}

impl Decode<'_, Sqlite> for Midnight {
    fn decode(value: SqliteValueRef<'_>) -> Bound<Self> {
        Ok(Midnight(<i64 as Decode<Sqlite>>::decode(value)?))
    }
}
