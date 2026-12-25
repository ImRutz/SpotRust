use crate::error::{Result, SpotrustError};
use crate::patches_data::{
    CSS_ADDS, CUSTOM_EXPERIMENTS, DISABLE_EXPERIMENTS, ENABLE_EXPERIMENTS, JS_PATCHES,
    PRODUCT_STATE_ADD, PRODUCT_STATE_ADD2,
};
use crate::rewriter;
use crate::zipfile::SpaArchive;

/// Marker appended to the patched JavaScript entry; `backup_state` looks for it.
pub const MARKER: &str = "// Patched by Spotrust";

/// Folder inside `xpui.spa` that receives the helper script and stylesheet.
pub const HELPER_DIR: &str = "spotrust";
pub const HELPER_JS_NAME: &str = "spotrust.js";
pub const HELPER_CSS_NAME: &str = "spotrust.css";

/// Entry names used by different Spotify generations.
const NPC_JS_ENTRIES: &[&str] = &["xpui.js", "xpui-snapshot.js"];
const NPC_CSS_ENTRIES: &[&str] = &["xpui.css", "xpui-snapshot.css"];
const PLAYLIST_JS_ENTRY: &str = "xpui-routes-playlist.js";

const HELPER_JS_TEMPLATE: &str = include_str!("helper/spotrust.js");
const HELPER_CSS_TEXT: &str = include_str!("helper/spotrust.css");

/// Regex that adds the Premium product-state overrides (`product_state`).
const PRODUCT_STATE_PATTERN: &str = r#"(this\.(?:productStateApi|_product_state)(?:|_service)=(.))(?=}|(?:,this\.cache=.)?,this\.productStateApi|,this\._events)"#;

/// Regex that injects the remote-config experiment override (`ForcedExp`).
const FORCED_EXP_PATTERN: &str = r#"((?:{configuration|{resolver|instance):(.).(?:getRemoteConfig|getUrlDispenserServiceClient).+?;)"#;

/// Minimum cache limit accepted by the `storage-size-config` override.
pub const MIN_CACHE_LIMIT: u32 = 500;
/// Maximum cache limit accepted by the `storage-size-config` override.
pub const MAX_CACHE_LIMIT: u32 = 20000;
/// Default cache limit written into `storage-size-config` (in MB).
pub const DEFAULT_CACHE_LIMIT: u32 = 500;

/// Knobs for `patch_archive`, mirroring SpotX's usual install switches.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Options {
    /// Hide podcasts, episodes and audiobooks shelves on Home (runtime helper).
    pub hide_podcasts: bool,
    /// Hide "Upgrade to Premium" buttons (runtime helper).
    pub hide_upgrade: bool,
    /// Cache limit (MB) for the `storage-size-config` override.
    pub cache_limit: u32,
}

impl Default for Options {
    fn default() -> Self {
        Options {
            hide_podcasts: false,
            hide_upgrade: true,
            cache_limit: DEFAULT_CACHE_LIMIT,
        }
    }
}

impl Options {
    pub fn sanitized(mut self) -> Self {
        self.cache_limit = self.cache_limit.clamp(MIN_CACHE_LIMIT, MAX_CACHE_LIMIT);
        self
    }
}

/// What `patch_archive` did, for the CLI to print.
#[derive(Debug, Clone, Default)]
pub struct PatchReport {
    pub js_entry: String,
    pub css_entry: String,
    /// Patch names that matched, with the number of replacements.
    pub applied: Vec<(String, usize)>,
    /// Optional patches whose pattern was absent in this Spotify build.
    pub skipped: Vec<String>,
    /// ForcedExp / product_state / helper injections.
    pub injected: Vec<String>,
    /// Characters appended to the stylesheet.
    pub css_bytes: usize,
}

impl PatchReport {
    pub fn summary(&self) -> String {
        format!(
            "{} patched · {} applied · {} skipped · {} helper injections",
            self.js_entry,
            self.applied.len(),
            self.skipped.len(),
            self.injected.len()
        )
    }
}

/// Picks the main JavaScript entry name for this Spotify build.
pub fn main_js_entry(archive: &SpaArchive) -> Option<&'static str> {
    NPC_JS_ENTRIES
        .iter()
        .copied()
        .find(|name| archive.get(name).is_some())
}

/// Picks the main stylesheet entry name for this Spotify build.
pub fn main_css_entry(archive: &SpaArchive) -> Option<&'static str> {
    NPC_CSS_ENTRIES
        .iter()
        .copied()
        .find(|name| archive.get(name).is_some())
}

fn entry_text(archive: &SpaArchive, name: &str) -> Result<String> {
    let entry = archive
        .get(name)
        .ok_or_else(|| SpotrustError::Zip(format!("archive entry not found: {name}")))?;
    String::from_utf8(entry.data.clone())
        .map_err(|_| SpotrustError::Zip(format!("entry {name} is not valid UTF-8")))
}

/// Builds the `$1,$2?.putOverridesValues?.({pairs:{...}})` replacement.
fn product_state_template(opt: &Options) -> String {
    let mut adds = PRODUCT_STATE_ADD.to_string();
    let add2 = PRODUCT_STATE_ADD2.replace("{0}", &opt.cache_limit.to_string());
    adds.push(',');
    adds.push_str(&add2);
    format!(r#"$1,$2?.putOverridesValues?.({{pairs:{{{adds}}}}})"#)
}

/// Builds the ForcedExp replacement with the experiment lists baked in.
pub fn forced_exp_template() -> String {
    let list = |items: &[&str]| -> String {
        items
            .iter()
            .map(|s| format!("'{s}'"))
            .collect::<Vec<_>>()
            .join(",")
    };
    let custom = CUSTOM_EXPERIMENTS
        .iter()
        .map(|(name, value)| format!("{{name:'{name}',value:'{value}'}}"))
        .collect::<Vec<_>>()
        .join(",");
    format!(
        "$1const experiments={{enable:[{}],disable:[{}],custom:[{}]}},setExpValue=(v,e,val)=>v&&(v.set?v.set(e,val):v[e]&&(v[e].value=val)),config=$2.getRemoteConfigResolver?.()||$2.getRemoteConfiguration?.();config&&((values=>{{for(const type in experiments)experiments[type].forEach(exp=>setExpValue(values,type==='custom'?exp.name:exp,type==='custom'?exp.value:type==='enable'));(window.Spotrust??={{}}).RemoteExp=values}})(config.values||config.activeProperties));",
        list(ENABLE_EXPERIMENTS),
        list(DISABLE_EXPERIMENTS),
        custom
    )
}

/// The runtime config object baked into the helper script.
pub fn helper_config_json(opt: &Options) -> String {
    format!(
        r#"{{"version":"{}","generator":"Spotrust {}","hidePodcasts":{},"hideUpgrade":{}}}"#,
        env!("CARGO_PKG_VERSION"),
        env!("CARGO_PKG_VERSION"),
        opt.hide_podcasts,
        opt.hide_upgrade
    )
}

/// The helper script with its config placeholder replaced.
pub fn helper_js(opt: &Options) -> String {
    HELPER_JS_TEMPLATE.replacen("__SPOTRUST_CONFIG__", &helper_config_json(opt), 1)
}

/// Injects the helper stylesheet link and script tag into `index.html`.
/// Returns the new HTML and whether anything changed.
pub fn inject_index_html(html: &str) -> (String, bool) {
    let mut out = html.to_string();
    let mut changed = false;

    let css_href = format!("/{HELPER_DIR}/{HELPER_CSS_NAME}");
    let js_src = format!("/{HELPER_DIR}/{HELPER_JS_NAME}");

    let css_tag = format!(r#"<link href="{css_href}" rel="stylesheet">"#);
    if !out.contains(&css_href)
        && let Some(idx) = out.find("</head>")
    {
        out.insert_str(idx, &css_tag);
        changed = true;
    }

    let js_tag = format!(r#"<script defer="defer" src="{js_src}"></script>"#);
    if !out.contains(&js_src)
        && let Some(idx) = out.find("<script")
    {
        out.insert_str(idx, &js_tag);
        changed = true;
    }
    (out, changed)
}

/// Applies every patch to the in-memory archive.
pub fn patch_archive(archive: &mut SpaArchive, opt: &Options) -> Result<PatchReport> {
    let opt = opt.clone().sanitized();
    let mut report = PatchReport::default();

    let js_entry = main_js_entry(archive)
        .ok_or_else(|| {
            SpotrustError::Zip("neither xpui.js nor xpui-snapshot.js found in xpui.spa".into())
        })?
        .to_string();
    report.js_entry = js_entry.clone();

    let mut js = entry_text(archive, &js_entry)?;

    for patch in JS_PATCHES {
        let entry_name = match patch.target {
            "main" => Some(js_entry.as_str()),
            "playlist" => Some(PLAYLIST_JS_ENTRY),
            other => {
                return Err(SpotrustError::Pool(format!(
                    "unknown patch target: {other}"
                )));
            }
        };
        let Some(entry_name) = entry_name else {
            continue;
        };
        if entry_name != js_entry && archive.get(entry_name).is_none() {
            report.skipped.push(patch.name.to_string());
            continue;
        }
        let source = if entry_name == js_entry {
            js.clone()
        } else {
            entry_text(archive, entry_name)?
        };
        // Cheap literal probe first: obsolete version-gated patches are skipped
        // without running their regex over the whole file.
        if !patch.probe.is_empty() && !patch.probe.iter().any(|p| source.contains(p)) {
            report.skipped.push(patch.name.to_string());
            continue;
        }
        let (edited, count) =
            rewriter::replace_all(&source, patch.pattern, patch.replacement, 0)
                .map_err(|e| SpotrustError::InvalidRegex(format!("{}: {e}", patch.name)))?;
        if count == 0 {
            if patch.required {
                return Err(SpotrustError::PatternNotFound(format!(
                    "{} ({} in {}) — this Spotify build may be newer than Spotrust; nothing was written",
                    patch.name, patch.pattern, js_entry
                )));
            }
            report.skipped.push(patch.name.to_string());
            continue;
        }
        report.applied.push((patch.name.to_string(), count));
        if entry_name == js_entry {
            js = edited;
        } else if let Some(entry) = archive.get_mut(entry_name) {
            entry.data = edited.into_bytes();
        }
    }

    // product_state: Premium overrides (ads off, premium catalogue, cache limit).
    let template = product_state_template(&opt);
    let (edited, count) = rewriter::replace_all(&js, PRODUCT_STATE_PATTERN, &template, 0)
        .map_err(|e| SpotrustError::InvalidRegex(format!("product_state: {e}")))?;
    if count == 0 {
        return Err(SpotrustError::PatternNotFound(format!(
            "product_state in {js_entry} — this Spotify build may be newer than Spotrust; nothing was written"
        )));
    }
    js = edited;
    report
        .applied
        .push(("VariousJs.product_state".to_string(), count));

    // ForcedExp: remote-config experiment overrides (disables upsell experiments etc.).
    let (edited, count) = rewriter::replace_all(&js, FORCED_EXP_PATTERN, &forced_exp_template(), 0)
        .map_err(|e| SpotrustError::InvalidRegex(format!("ForcedExp: {e}")))?;
    if count == 0 {
        return Err(SpotrustError::PatternNotFound(format!(
            "ForcedExp in {js_entry} — this Spotify build may be newer than Spotrust; nothing was written"
        )));
    }
    js = edited;
    report.applied.push(("others.ForcedExp".to_string(), count));

    // Marker comment at the end of the JS entry.
    if !js.contains(MARKER) {
        if !js.ends_with('\n') {
            js.push('\n');
        }
        js.push_str(MARKER);
        js.push(' ');
        js.push_str(env!("CARGO_PKG_VERSION"));
        js.push('\n');
    }
    if let Some(entry) = archive.get_mut(&js_entry) {
        entry.data = js.into_bytes();
    }

    // Stylesheet: append the ad-section hides and the helper rules.
    if let Some(css_entry) = main_css_entry(archive).map(str::to_string) {
        report.css_entry = css_entry.clone();
        let mut css = entry_text(archive, &css_entry)?;
        let before = css.len();
        for add in CSS_ADDS {
            if !css.contains(add.css.trim()) {
                css.push_str(add.css);
                css.push('\n');
            }
        }
        report.css_bytes = css.len().saturating_sub(before);
        if let Some(entry) = archive.get_mut(&css_entry) {
            entry.data = css.into_bytes();
        }
    }

    // Helper script + stylesheet under spotrust/ inside the archive.
    let js_name = format!("{HELPER_DIR}/{HELPER_JS_NAME}");
    let css_name = format!("{HELPER_DIR}/{HELPER_CSS_NAME}");
    archive.insert(&js_name, helper_js(&opt).into_bytes(), false);
    archive.insert(&css_name, HELPER_CSS_TEXT.as_bytes().to_vec(), false);
    report.injected.push(js_name);
    report.injected.push(css_name);

    // index.html: link the helper assets.
    if archive.get("index.html").is_some() {
        let html = entry_text(archive, "index.html")?;
        let (edited, changed) = inject_index_html(&html);
        if changed {
            if let Some(entry) = archive.get_mut("index.html") {
                entry.data = edited.into_bytes();
            }
            report.injected.push("index.html helper tags".to_string());
        }
    } else {
        return Err(SpotrustError::Zip(
            "index.html not found in xpui.spa — cannot inject Spotrust helper".into(),
        ));
    }

    Ok(report)
}
