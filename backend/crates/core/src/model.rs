//! Data model shared by backend, CLI and (de)serializers.
//! Every on-disk format carries `schema_version` so future migrations are possible.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub const SCHEMA_VERSION: u32 = 1;

fn default_schema_version() -> u32 {
    SCHEMA_VERSION
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum Method {
    #[default]
    Get,
    Post,
    Put,
    Patch,
    Delete,
    Head,
    Options,
}

impl Method {
    pub fn as_str(self) -> &'static str {
        match self {
            Method::Get => "GET",
            Method::Post => "POST",
            Method::Put => "PUT",
            Method::Patch => "PATCH",
            Method::Delete => "DELETE",
            Method::Head => "HEAD",
            Method::Options => "OPTIONS",
        }
    }
}

/// A variable. `secret` values never leave the server (no export, no public link).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Var {
    #[serde(default)]
    pub value: String,
    #[serde(default, skip_serializing_if = "is_false")]
    pub secret: bool,
}

fn is_false(b: &bool) -> bool {
    !*b
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Auth {
    #[default]
    None,
    Bearer {
        token: String,
    },
    Basic {
        username: String,
        password: String,
    },
    ApiKey {
        name: String,
        value: String,
        #[serde(default)]
        location: ApiKeyLocation,
    },
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ApiKeyLocation {
    #[default]
    Header,
    Query,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Body {
    None,
    Json {
        content: String,
    },
    Raw {
        content: String,
    },
    Graphql {
        query: String,
        #[serde(default)]
        variables: String,
    },
    FormUrlencoded {
        fields: BTreeMap<String, String>,
    },
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Request {
    pub name: String,
    #[serde(default)]
    pub method: Method,
    pub url: String,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub headers: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "is_none_auth")]
    pub auth: Option<Auth>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub body: Option<Body>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub pre_request_script: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub tests: String,
}

fn is_none_auth(a: &Option<Auth>) -> bool {
    matches!(a, None | Some(Auth::None))
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Folder {
    pub name: String,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub vars: BTreeMap<String, Var>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub folders: Vec<Folder>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub requests: Vec<Request>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Collection {
    #[serde(default = "default_schema_version")]
    pub schema_version: u32,
    pub name: String,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub vars: BTreeMap<String, Var>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub folders: Vec<Folder>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub requests: Vec<Request>,
}

impl Collection {
    pub fn new(name: impl Into<String>) -> Self {
        Collection {
            schema_version: SCHEMA_VERSION,
            name: name.into(),
            vars: BTreeMap::new(),
            folders: Vec::new(),
            requests: Vec::new(),
        }
    }

    /// Depth-first walk: (path, &Request). Path is the folder chain, e.g. ["users", "admin"].
    pub fn walk(&self) -> Vec<(Vec<String>, &Request)> {
        fn go<'a>(
            path: &mut Vec<String>,
            f: &'a Folder,
            out: &mut Vec<(Vec<String>, &'a Request)>,
        ) {
            for r in &f.requests {
                out.push((path.clone(), r));
            }
            for sub in &f.folders {
                path.push(sub.name.clone());
                go(path, sub, out);
                path.pop();
            }
        }
        let mut out = Vec::new();
        for r in &self.requests {
            out.push((Vec::new(), r));
        }
        for f in &self.folders {
            let mut path = vec![f.name.clone()];
            go(&mut path, f, &mut out);
        }
        out
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Environment {
    #[serde(default = "default_schema_version")]
    pub schema_version: u32,
    pub name: String,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub vars: BTreeMap<String, Var>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn walk_keeps_folder_order() {
        let mut c = Collection::new("demo");
        c.requests.push(Request {
            name: "root".into(),
            url: "/".into(),
            ..Default::default()
        });
        let mut folder = Folder {
            name: "users".into(),
            ..Default::default()
        };
        folder.requests.push(Request {
            name: "create".into(),
            url: "/users".into(),
            ..Default::default()
        });
        c.folders.push(folder);
        let names: Vec<_> = c
            .walk()
            .iter()
            .map(|(p, r)| (p.join("/"), r.name.clone()))
            .collect();
        assert_eq!(
            names,
            vec![
                ("".into(), "root".into()),
                ("users".into(), "create".into())
            ]
        );
    }
}
