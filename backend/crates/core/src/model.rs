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

fn is_true(b: &bool) -> bool {
    *b
}

fn yes() -> bool {
    true
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Auth {
    #[default]
    None,
    /// Pakai auth milik koleksi. Hanya berarti di level request; koleksi sendiri tidak
    /// pernah menghasilkan header dari varian ini.
    Inherit,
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

impl Auth {
    fn is_none(&self) -> bool {
        matches!(self, Auth::None)
    }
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
    /// `multipart/form-data`. Urutan dipertahankan dan nama boleh berulang (array form).
    Multipart {
        fields: Vec<MultipartField>,
    },
}

/// Satu field multipart. `value` untuk teks; `file` untuk unggahan.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct MultipartField {
    pub name: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub value: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub file: Option<FilePart>,
}

/// Isi file ditulis base64 supaya dokumen koleksi tetap JSON/YAML yang bisa di-diff.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct FilePart {
    pub file_name: String,
    #[serde(default)]
    pub content_type: String,
    #[serde(default)]
    pub data: String,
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
    /// Nama header warisan koleksi yang tidak dikirim untuk request ini (case-insensitive).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub disabled_headers: Vec<String>,
}

fn is_none_auth(a: &Option<Auth>) -> bool {
    matches!(a, None | Some(Auth::None))
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Folder {
    pub name: String,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub vars: BTreeMap<String, Var>,
    /// Header yang diwariskan ke semua request di folder ini. Request/anak menang per nama.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub headers: BTreeMap<String, String>,
    /// Auth folder. Default `Inherit` = ikut koleksi/induknya.
    #[serde(default = "inherit")]
    pub auth: Auth,
    #[serde(default = "yes", skip_serializing_if = "is_true")]
    pub headers_enabled: bool,
    #[serde(default = "yes", skip_serializing_if = "is_true")]
    pub auth_enabled: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub folders: Vec<Folder>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub requests: Vec<Request>,
}

fn inherit() -> Auth {
    Auth::Inherit
}

impl Default for Folder {
    fn default() -> Self {
        Folder {
            name: String::new(),
            vars: BTreeMap::new(),
            headers: BTreeMap::new(),
            // Folder baru tidak mengubah auth induknya sampai diisi sendiri.
            auth: Auth::Inherit,
            headers_enabled: true,
            auth_enabled: true,
            folders: Vec::new(),
            requests: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Collection {
    #[serde(default = "default_schema_version")]
    pub schema_version: u32,
    pub name: String,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub vars: BTreeMap<String, Var>,
    /// Header yang diwariskan ke semua request. Request menang per nama.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub headers: BTreeMap<String, String>,
    /// Auth default koleksi; request memakai ini bila auth-nya `inherit`.
    #[serde(default, skip_serializing_if = "Auth::is_none")]
    pub auth: Auth,
    /// `false` = header warisan tidak dikirim, tanpa menghapus isinya.
    #[serde(default = "yes", skip_serializing_if = "is_true")]
    pub headers_enabled: bool,
    /// `false` = auth warisan tidak diterapkan, tanpa menghapus isinya.
    #[serde(default = "yes", skip_serializing_if = "is_true")]
    pub auth_enabled: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub folders: Vec<Folder>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub requests: Vec<Request>,
}

/// Default hasil penggabungan rantai `koleksi → folder → folder`. Sudah resolve: tidak
/// pernah berisi `Auth::Inherit`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Defaults {
    pub headers: BTreeMap<String, String>,
    pub auth: Auth,
}

impl Defaults {
    /// Tambahkan satu level rantai (koleksi atau folder) di atas default sebelumnya.
    /// Level dengan `headers_enabled=false` tidak menyumbang header; `auth == Inherit`
    /// berarti level ini tidak mengubah auth warisan.
    pub fn push(
        mut self,
        headers: &BTreeMap<String, String>,
        headers_enabled: bool,
        auth: &Auth,
        auth_enabled: bool,
    ) -> Self {
        if headers_enabled {
            for (k, v) in headers {
                let lower = k.to_ascii_lowercase();
                // Buang entri lama dengan nama sama (case-insensitive) sebelum menimpa.
                self.headers
                    .retain(|existing, _| existing.to_ascii_lowercase() != lower);
                self.headers.insert(k.clone(), v.clone());
            }
        }
        if auth_enabled && !matches!(auth, Auth::Inherit) {
            self.auth = auth.clone();
        }
        self
    }
}

impl Collection {
    pub fn new(name: impl Into<String>) -> Self {
        Collection {
            schema_version: SCHEMA_VERSION,
            name: name.into(),
            vars: BTreeMap::new(),
            headers: BTreeMap::new(),
            auth: Auth::None,
            headers_enabled: true,
            auth_enabled: true,
            folders: Vec::new(),
            requests: Vec::new(),
        }
    }

    /// Default dari koleksi saja (level teratas rantai).
    pub fn defaults(&self) -> Defaults {
        Defaults::default().push(
            &self.headers,
            self.headers_enabled,
            &self.auth,
            self.auth_enabled,
        )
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
