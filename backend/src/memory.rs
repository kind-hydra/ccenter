//! Reload memory-package handoff: serialize volatile state, optionally sanitize
//! (CVE/hijack response), and persist it for the next instance to load.
use anyhow::Result;
use serde_json::Value;
use std::path::Path;

/// Sanitization rules from CCENTER_MEM_SANITIZE (comma-separated package keys).
/// EMPTY by default => sanitizing is OFF and the package passes through intact.
pub fn rules() -> Vec<String> {
    std::env::var("CCENTER_MEM_SANITIZE")
        .unwrap_or_default()
        .split(',')
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect()
}

/// Drop listed top-level keys. No rules (the default) => no-op.
pub fn sanitize(mut pkg: Value, rules: &[String]) -> Value {
    if rules.is_empty() {
        return pkg;
    }
    if let Some(obj) = pkg.as_object_mut() {
        for r in rules {
            obj.remove(r);
        }
    }
    pkg
}

pub fn save(path: &Path, pkg: &Value) -> Result<()> {
    if let Some(p) = path.parent() {
        let _ = std::fs::create_dir_all(p);
    }
    let comp = zstd::encode_all(pkg.to_string().as_bytes(), 3)?;
    let tmp = path.with_extension("pkg.tmp");
    std::fs::write(&tmp, comp)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o600));
    }
    std::fs::rename(&tmp, path)?;
    Ok(())
}

pub fn load(path: &Path) -> Option<Value> {
    let comp = std::fs::read(path).ok()?;
    let raw = zstd::decode_all(&comp[..]).ok()?;
    serde_json::from_slice(&raw).ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn sanitize_empty_is_noop() {
        let p = json!({"tokens":{"a":1},"seen":{"b":2}});
        assert_eq!(sanitize(p.clone(), &[]), p);
    }
    #[test]
    fn sanitize_removes_only_listed_keys() {
        let p = json!({"tokens":{"a":1},"seen":{"b":2},"captcha":{"c":3}});
        let r = sanitize(p, &["tokens".into(), "captcha".into()]);
        assert!(r.get("tokens").is_none());
        assert!(r.get("captcha").is_none());
        assert!(r.get("seen").is_some());
    }
    #[test]
    fn save_load_roundtrip() {
        crate::crypto::init();
        let d = std::env::temp_dir().join(format!("ccmem-{}-{}", std::process::id(), crate::crypto::rand_hex16()));
        let _ = std::fs::create_dir_all(&d);
        let p = d.join("m.pkg");
        let v = json!({"x":[1,2,3],"y":"z"});
        save(&p, &v).unwrap();
        assert_eq!(load(&p).unwrap(), v);
        let _ = std::fs::remove_dir_all(&d);
    }
}
