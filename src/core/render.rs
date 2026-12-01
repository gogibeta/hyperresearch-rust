use crate::core::profiles::{builtin_profile, Profile};
use anyhow::Result;
use minijinja::{syntax::SyntaxConfig, Environment, Value};

pub fn render_template(
    template: &str,
    profile: &Profile,
    hpr_path: &str,
    platform: &str,
) -> Result<String> {
    let mut env = Environment::new();
    let syntax = SyntaxConfig::builder()
        .variable_delimiters("<<", ">>")
        .block_delimiters("<%", "%>")
        .comment_delimiters("<#", "#>")
        .build()?;
    env.set_syntax(syntax);

    env.add_filter("dash", |val: Value| -> String {
        if let Ok(mut iter) = val.try_iter() {
            let parts: Vec<String> = iter.by_ref().map(|v| v.to_string()).collect();
            if parts.len() == 2 {
                return format!("{}–{}", parts[0], parts[1]);
            }
            return parts.join("–");
        }
        val.to_string()
    });

    env.add_template("tpl", template)?;
    let tpl = env.get_template("tpl")?;

    let light = builtin_profile("light").unwrap();
    let full = builtin_profile("full").unwrap();
    let premier = builtin_profile("premier").unwrap();
    let dissertation = builtin_profile("dissertation").unwrap();

    let ctx = minijinja::context! {
        p => profile,
        light => light,
        full => full,
        premier => premier,
        dissertation => dissertation,
        hpr => hpr_path,
        hpr_path => hpr_path,
        platform => platform,
    };

    match tpl.render(ctx) {
        Ok(rendered) => Ok(rendered),
        Err(_) => {
            // Fallback: simple literal substitution for templates that use raw markers
            Ok(template
                .replace("{hpr_path}", hpr_path)
                .replace("<< hpr >>", hpr_path))
        }
    }
}
