#[macro_export]
macro_rules! kept {
    ($($t:ty),* $(,)?) => {
        $(const _: () = {
            use $crate::serde_json::{Error, Value, value};
            use serde::{Deserialize, Deserializer, Serialize, Serializer, de, ser};

            #[inline(never)]
            fn read(v: Value) -> Result<$t, Error> {
                <$t>::deserialize(v)
            }

            #[inline(never)]
            fn write(it: &$t) -> Result<Value, Error> {
                <$t>::serialize(it, value::Serializer)
            }

            impl<'de> Deserialize<'de> for $t {
                fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
                    read(Value::deserialize(d)?).map_err(de::Error::custom)
                }
            }

            impl Serialize for $t {
                fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
                    write(self).map_err(ser::Error::custom)?.serialize(s)
                }
            }
        };)*
    };
}
