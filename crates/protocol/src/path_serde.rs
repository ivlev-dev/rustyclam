use serde::de::{self, Deserializer};
use serde::ser::{SerializeMap, SerializeSeq, Serializer};
use serde::{Deserialize, Serialize};
use std::ffi::OsString;
use std::path::{Path, PathBuf};

#[derive(Deserialize)]
#[serde(untagged)]
enum PathWire {
    Text(String),
    Unix { unix_bytes: Vec<u8> },
    Windows { windows_wide: Vec<u16> },
}

impl PathWire {
    fn into_path(self) -> Result<PathBuf, String> {
        match self {
            PathWire::Text(value) => Ok(PathBuf::from(value)),
            PathWire::Unix { unix_bytes } => {
                #[cfg(unix)]
                {
                    use std::os::unix::ffi::OsStringExt;
                    Ok(PathBuf::from(OsString::from_vec(unix_bytes)))
                }
                #[cfg(not(unix))]
                {
                    let _ = unix_bytes;
                    Err(String::from("путь unix_bytes допустим только на Unix"))
                }
            }
            PathWire::Windows { windows_wide } => {
                #[cfg(windows)]
                {
                    use std::os::windows::ffi::OsStringExt;
                    Ok(PathBuf::from(OsString::from_wide(&windows_wide)))
                }
                #[cfg(not(windows))]
                {
                    let _ = windows_wide;
                    Err(String::from("путь windows_wide допустим только на Windows"))
                }
            }
        }
    }
}

struct PathRef<'a>(&'a Path);

impl Serialize for PathRef<'_> {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        if let Some(text) = self.0.to_str() {
            return serializer.serialize_str(text);
        }
        #[cfg(unix)]
        {
            use std::os::unix::ffi::OsStrExt;
            let bytes = self.0.as_os_str().as_bytes();
            let mut map = serializer.serialize_map(Some(1))?;
            map.serialize_entry("unix_bytes", &bytes)?;
            map.end()
        }
        #[cfg(windows)]
        {
            use std::os::windows::ffi::OsStrExt;
            let wide: Vec<u16> = self.0.as_os_str().encode_wide().collect();
            let mut map = serializer.serialize_map(Some(1))?;
            map.serialize_entry("windows_wide", &wide)?;
            map.end()
        }
        #[cfg(not(any(unix, windows)))]
        {
            serializer.serialize_str(&self.0.to_string_lossy())
        }
    }
}

pub fn serialize<S>(path: &Path, serializer: S) -> Result<S::Ok, S::Error>
where
    S: Serializer,
{
    PathRef(path).serialize(serializer)
}

pub fn deserialize<'de, D>(deserializer: D) -> Result<PathBuf, D::Error>
where
    D: Deserializer<'de>,
{
    let wire = PathWire::deserialize(deserializer)?;
    wire.into_path().map_err(de::Error::custom)
}

pub mod option {
    use super::*;

    pub fn serialize<S>(value: &Option<PathBuf>, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        match value {
            Some(path) => super::serialize(path, serializer),
            None => serializer.serialize_none(),
        }
    }

    pub fn deserialize<'de, D>(deserializer: D) -> Result<Option<PathBuf>, D::Error>
    where
        D: Deserializer<'de>,
    {
        let wire = Option::<PathWire>::deserialize(deserializer)?;
        match wire {
            Some(value) => value.into_path().map(Some).map_err(de::Error::custom),
            None => Ok(None),
        }
    }
}

pub mod vec {
    use super::*;

    pub fn serialize<S>(values: &[PathBuf], serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        let mut seq = serializer.serialize_seq(Some(values.len()))?;
        for value in values {
            seq.serialize_element(&PathRef(value.as_path()))?;
        }
        seq.end()
    }

    pub fn deserialize<'de, D>(deserializer: D) -> Result<Vec<PathBuf>, D::Error>
    where
        D: Deserializer<'de>,
    {
        let values = Vec::<PathWire>::deserialize(deserializer)?;
        values
            .into_iter()
            .map(|value| value.into_path().map_err(de::Error::custom))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Debug, Serialize, Deserialize)]
    struct Single {
        #[serde(with = "crate::path_serde")]
        path: PathBuf,
    }

    #[test]
    fn utf8_path_serializes_as_string() {
        let path = PathBuf::from("/tmp/пример/file.txt");
        let json = serde_json::to_string(&Single { path: path.clone() }).unwrap();
        assert_eq!(json, "{\"path\":\"/tmp/пример/file.txt\"}");
        let decoded: Single = serde_json::from_str(&json).unwrap();
        assert_eq!(decoded.path, path);
    }

    #[test]
    fn unix_non_utf8_path_roundtrips_and_keeps_legacy_strings() {
        #[cfg(unix)]
        {
            use std::os::unix::ffi::OsStringExt;
            let path = PathBuf::from(OsString::from_vec(vec![b'/', b't', b'm', b'p', b'/', 0xff]));
            let json = serde_json::to_string(&Single { path: path.clone() }).unwrap();
            assert!(json.contains("\"unix_bytes\""));
            let decoded: Single = serde_json::from_str(&json).unwrap();
            assert_eq!(decoded.path, path);
        }
        let legacy: Single = serde_json::from_str("{\"path\":\"/var/lib/clamav\"}").unwrap();
        assert_eq!(legacy.path, PathBuf::from("/var/lib/clamav"));
    }

    #[derive(Serialize, Deserialize)]
    struct Sample {
        #[serde(with = "crate::path_serde::option")]
        option: Option<PathBuf>,
        #[serde(with = "crate::path_serde::vec")]
        vec: Vec<PathBuf>,
    }

    #[test]
    fn option_and_vec_roundtrip() {
        let sample = Sample {
            option: Some(PathBuf::from("/a")),
            vec: vec![PathBuf::from("/b"), PathBuf::from("/c")],
        };
        let json = serde_json::to_string(&sample).unwrap();
        assert_eq!(json, r#"{"option":"/a","vec":["/b","/c"]}"#);
        let decoded: Sample = serde_json::from_str(&json).unwrap();
        assert_eq!(decoded.option, sample.option);
        assert_eq!(decoded.vec, sample.vec);

        let none: Sample = serde_json::from_str(r#"{"option":null,"vec":[]}"#).unwrap();
        assert_eq!(none.option, None);
        assert!(none.vec.is_empty());
    }

    #[test]
    fn rejects_foreign_encoding_for_other_platform() {
        #[cfg(unix)]
        {
            let error = serde_json::from_str::<Single>(r#"{"path":{"windows_wide":[47,116]}}"#)
                .expect_err("windows_wide on unix must fail");
            let _ = error;
        }
        #[cfg(windows)]
        {
            let error = serde_json::from_str::<Single>(r#"{"path":{"unix_bytes":[47,116]}}"#)
                .expect_err("unix_bytes on windows must fail");
            let _ = error;
        }
    }
}
