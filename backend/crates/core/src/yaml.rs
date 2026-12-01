//! Deterministic YAML (de)serialization: one file per collection, byte-stable for clean Git diffs.

use crate::model::{Collection, Environment, Request};

#[derive(Debug)]
pub struct YamlError(pub String);

impl std::fmt::Display for YamlError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.0)
    }
}
impl std::error::Error for YamlError {}

impl From<serde_yaml_ng::Error> for YamlError {
    fn from(e: serde_yaml_ng::Error) -> Self {
        YamlError(e.to_string())
    }
}

/// All structs use `BTreeMap` for maps, so field and key order is stable across runs.
pub fn collection_to_yaml(c: &Collection) -> Result<String, YamlError> {
    Ok(serde_yaml_ng::to_string(c)?)
}

pub fn collection_from_yaml(s: &str) -> Result<Collection, YamlError> {
    let c: Collection = serde_yaml_ng::from_str(s)?;
    if c.schema_version > crate::model::SCHEMA_VERSION {
        return Err(YamlError(format!(
            "schema_version {} is newer than supported {}",
            c.schema_version,
            crate::model::SCHEMA_VERSION
        )));
    }
    Ok(c)
}

pub fn request_to_yaml(r: &Request) -> Result<String, YamlError> {
    Ok(serde_yaml_ng::to_string(r)?)
}

pub fn request_from_yaml(s: &str) -> Result<Request, YamlError> {
    Ok(serde_yaml_ng::from_str(s)?)
}

pub fn environment_to_yaml(e: &Environment) -> Result<String, YamlError> {
    Ok(serde_yaml_ng::to_string(e)?)
}

pub fn environment_from_yaml(s: &str) -> Result<Environment, YamlError> {
    Ok(serde_yaml_ng::from_str(s)?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Auth, Body, Folder, Method, Var};
    use std::collections::BTreeMap;

    fn demo() -> Collection {
        let mut c = Collection::new("Demo API");
        c.vars.insert(
            "base_url".into(),
            Var {
                value: "https://api.test".into(),
                secret: false,
            },
        );
        c.vars.insert(
            "token".into(),
            Var {
                value: "t0k".into(),
                secret: true,
            },
        );
        let mut headers = BTreeMap::new();
        headers.insert("Content-Type".to_string(), "application/json".to_string());
        headers.insert("Accept".to_string(), "application/json".to_string());
        let req = Request {
            name: "Create User".into(),
            method: Method::Post,
            url: "{{base_url}}/users".into(),
            headers,
            auth: Some(Auth::Bearer {
                token: "{{token}}".into(),
            }),
            body: Some(Body::Json {
                content: "{ \"name\": \"Budi\" }".into(),
            }),
            ..Default::default()
        };
        c.folders.push(Folder {
            name: "users".into(),
            requests: vec![req],
            ..Default::default()
        });
        c
    }

    #[test]
    fn roundtrip_and_stability() {
        let c = demo();
        let a = collection_to_yaml(&c).unwrap();
        let b = collection_to_yaml(&collection_from_yaml(&a).unwrap()).unwrap();
        assert_eq!(a, b, "yaml must be byte-stable");
        assert!(a.contains("schema_version: 1"));
        assert!(a.contains("Create User"));
    }

    #[test]
    fn newer_schema_is_rejected() {
        let err = collection_from_yaml("schema_version: 99\nname: x\n").unwrap_err();
        assert!(err.to_string().contains("newer than supported"));
    }

    #[test]
    fn readme_example_parses() {
        let src = "name: Create User\nmethod: POST\nurl: \"{{base_url}}/users\"\n\
                   headers: { Content-Type: application/json }\n\
                   auth: { type: bearer, token: \"{{token}}\" }\n\
                   body: { type: json, content: '{ \"name\": \"Budi\" }' }\n\
                   pre_request_script: \"\"\n\
                   tests: |\n  expect(res.status).toBe(201)\n";
        let r = request_from_yaml(src).unwrap();
        assert_eq!(r.method, Method::Post);
        assert_eq!(
            r.auth,
            Some(Auth::Bearer {
                token: "{{token}}".into()
            })
        );
        assert!(r.tests.contains("toBe(201)"));
    }
}
