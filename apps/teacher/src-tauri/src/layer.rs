//! Internet rules of the running lesson (2.8.2–2.8.6).

use crate::app::App;
use crate::engine::{DesiredState, Link, LinkLayer};
use crate::error::{AppError, Result};
use crate::lesson::{each, lock_gate, ActionResult, AllWord, Targets};
use crate::policy::normalize_exe;
use crate::templates;
use linor_core::consts::LAYER_MAX_RULES;
use linor_core::crypto::Pk;
use linor_core::policy::base::MayAllow;
use linor_core::policy::layer::LayerMode;
use linor_core::policy::{normalize_rule, valid_category, Effective, Layer, Rule};
use linor_core::proto::{ErrCode, LayerApplyArgs, LayerApplyData};
use linor_net::rpc::{RpcClient, RpcError};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::time::Instant;
use uuid::Uuid;

/// The layer that every computer of the lesson must have.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum WantedLayer {
    #[default]
    None,
    Inline(Layer),
    /// A saved template and its rules, which the panel shows.
    Template(Uuid, Layer),
}

impl WantedLayer {
    pub fn layer(&self) -> Option<&Layer> {
        match self {
            Self::None => None,
            Self::Inline(layer) | Self::Template(_, layer) => Some(layer),
        }
    }

    pub fn template_id(&self) -> Option<Uuid> {
        match self {
            Self::Template(id, _) => Some(*id),
            _ => None,
        }
    }
}

// ---- changes made in the panel ----

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LayerList {
    Allow,
    Block,
}

/// One change in the panel.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(tag = "t", rename_all = "snake_case")]
pub enum LayerChange {
    Add {
        list: LayerList,
        text: String,
    },
    Remove {
        list: LayerList,
        rule: String,
    },
    Mode {
        mode: LayerMode,
    },
    Category {
        name: String,
        open: bool,
    },
    Exe {
        name: String,
        block: bool,
    },
    AllowExe {
        name: String,
        allow: bool,
    },
    OnlyExe {
        on: bool,
    },
    /// Every site is closed: also the allowed ones leave the list.
    Shut,
    DevMode {
        on: bool,
    },
}

/// The layer after a change. A rule is only in one of the lists: the last choice counts.
pub fn changed(mut layer: Layer, change: LayerChange) -> Result<Layer> {
    match change {
        LayerChange::Mode { mode } => layer.mode = mode,
        LayerChange::DevMode { on } => layer.dev_mode = on,
        LayerChange::OnlyExe { on } => layer.only_exe = on,
        LayerChange::Shut => {
            layer.mode = LayerMode::Allowlist;
            layer.allow.clear();
        }
        LayerChange::Category { name, open } => {
            layer.open_categories.retain(|n| *n != name);
            if open {
                if !valid_category(&name) {
                    return Err(AppError::new("bad_request"));
                }
                layer.open_categories.push(name);
            }
        }
        LayerChange::Exe { name, block } => {
            layer.block_exe.retain(|n| *n != name);
            if block {
                let name = normalize_exe(&name)?;
                layer.block_exe.retain(|n| *n != name);
                layer.allow_exe.retain(|n| *n != name);
                layer.block_exe.push(name);
            }
        }
        LayerChange::AllowExe { name, allow } => {
            layer.allow_exe.retain(|n| *n != name);
            if allow {
                let name = normalize_exe(&name)?;
                layer.block_exe.retain(|n| *n != name);
                layer.allow_exe.retain(|n| *n != name);
                layer.allow_exe.push(name);
            }
        }
        // A ready set of sites comes as several names.
        LayerChange::Add { list, text } => {
            let bad = || AppError::new("bad_rule");
            let rules: std::result::Result<Vec<_>, _> =
                text.split_whitespace().map(normalize_rule).collect();
            let rules = rules.map_err(|_| bad())?;
            if rules.is_empty() {
                return Err(bad());
            }
            for rule in rules {
                let (to, from) = match list {
                    LayerList::Allow if rule.is_path() => return Err(bad()),
                    LayerList::Allow => (&mut layer.allow, &mut layer.block),
                    LayerList::Block => (&mut layer.block, &mut layer.allow),
                };
                from.retain(|r| *r != rule);
                if !to.contains(&rule) {
                    if to.len() >= LAYER_MAX_RULES {
                        return Err(AppError::new("too_many_rules").with("max", LAYER_MAX_RULES));
                    }
                    to.push(rule);
                }
            }
        }
        LayerChange::Remove { list, rule } => {
            let from = match list {
                LayerList::Allow => &mut layer.allow,
                LayerList::Block => &mut layer.block,
            };
            from.retain(|r| Rule::to_string(r) != rule);
        }
    }
    Ok(layer)
}

/// A part of the layer that the base policy of a computer does not let through (2.8.4).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Part {
    Mode,
    Allow,
    OpenCategories,
    DevMode,
}

pub fn missing_parts(layer: &Layer, effective: &Effective) -> Vec<Part> {
    let mode = layer.mode == LayerMode::Allowlist && effective.mode == LayerMode::Inherit;
    let allow = !layer.allow.is_empty() && effective.may_allow == MayAllow::None;
    let open = |name| effective.open_categories.contains(name);
    [
        (mode, Part::Mode),
        (allow, Part::Allow),
        (
            !layer.open_categories.iter().all(open),
            Part::OpenCategories,
        ),
        (layer.dev_mode && !effective.dev_mode, Part::DevMode),
    ]
    .into_iter()
    .filter_map(|(missing, part)| missing.then_some(part))
    .collect()
}

// ---- one computer ----

/// The computer has another layer than the wanted one. A refusal counts as an answer and is
/// repeated only after a change of the layer or of the base policy.
pub fn outdated(link: &Link, desired: &DesiredState) -> bool {
    let known = &link.layer;
    if known.rev != Some(desired.layer_rev) {
        return true;
    }
    let dropped = known.error.is_none() && !known.active;
    desired.layer != WantedLayer::None && (known.serial != link.base_serial || dropped)
}

fn layer_error(e: RpcError) -> AppError {
    match e {
        RpcError::Remote {
            code: ErrCode::NotFound,
            msg,
            ..
        } if msg == "no_policy" => AppError::new("no_policy"),
        e => e.into(),
    }
}

async fn send(
    app: &App,
    pk: &Pk,
    rpc: &RpcClient,
    want: &WantedLayer,
    left_ms: Option<i64>,
) -> Result<Option<Effective>> {
    let call = |args: LayerApplyArgs| async move {
        rpc.call::<LayerApplyData>("guard.lesson.apply", &args)
            .await
            .map(|data| Some(data.effective))
            .map_err(layer_error)
    };
    match want {
        WantedLayer::None => {
            let done: std::result::Result<Value, _> =
                rpc.call("guard.lesson.clear", &json!({})).await;
            done.map_err(AppError::from)?;
            Ok(None)
        }
        WantedLayer::Inline(layer) => {
            call(LayerApplyArgs {
                layer: Some(layer.clone()),
                template_id: None,
                duration_ms: left_ms,
            })
            .await
        }
        WantedLayer::Template(id, _) => {
            let args = LayerApplyArgs {
                layer: None,
                template_id: Some(*id),
                duration_ms: left_ms,
            };
            // The background task may not have been here yet.
            templates::put_missing(app, pk, rpc, *id).await?;
            match call(args.clone()).await {
                // The computer lost the file.
                Err(e) if e.code == ErrCode::NotFound.as_str() => {
                    templates::put(app, pk, rpc, *id).await?;
                    call(args).await
                }
                result => result,
            }
        }
    }
}

/// Brings the layer of one computer to the wanted one. The caller holds `lock_gate` of the
/// link. Refusals are remembered for the panel.
pub async fn apply(app: &App, pk: &Pk, rpc: &RpcClient, lesson_id: Uuid) -> Result<()> {
    let (want, rev, serial) = {
        let state = app.engine.state();
        let lesson = state.lesson.as_ref().filter(|l| l.lesson_id == lesson_id);
        let Some((lesson, link)) = lesson.zip(state.links.get(pk)) else {
            return Ok(());
        };
        let desired = &lesson.desired;
        (desired.layer.clone(), desired.layer_rev, link.base_serial)
    };
    let left_ms = app.exams.left_ms(lesson_id);
    let result = send(app, pk, rpc, &want, left_ms).await;
    if result.as_ref().is_err_and(AppError::is_network) {
        return result.map(|_| ());
    }
    let mut state = app.engine.state();
    let link = state.links.get_mut(pk);
    if let Some(link) = link.filter(|l| l.claimed.is_some_and(|(id, _)| id == lesson_id)) {
        let effective = result.as_ref().ok().and_then(Option::as_ref);
        link.layer = LinkLayer {
            rev: Some(rev),
            serial,
            at: Some(Instant::now()),
            active: effective.is_some(),
            // An agent that knows no layers has nothing to clear.
            error: want
                .layer()
                .and(result.as_ref().err().map(|e| e.code.clone())),
            partial: want
                .layer()
                .zip(effective)
                .map(|(layer, effective)| missing_parts(layer, effective))
                .unwrap_or_default(),
        };
    }
    result.map(|_| ())
}

/// Called often: does something only when the computer has another layer. Only a network
/// error is an error here.
pub async fn keep(app: &App, pk: &Pk, rpc: &RpcClient, lesson_id: Uuid) -> Result<()> {
    let wrong = || {
        let state = app.engine.state();
        let lesson = state.lesson.as_ref().filter(|l| l.lesson_id == lesson_id);
        lesson
            .zip(state.links.get(pk))
            .is_some_and(|(lesson, link)| outdated(link, &lesson.desired))
    };
    if !wrong() {
        return Ok(());
    }
    let gate = lock_gate(app, pk)?;
    let _sending = gate.lock().await;
    if !wrong() {
        return Ok(());
    }
    match apply(app, pk, rpc, lesson_id).await {
        Err(e) if !e.is_network() => {
            tracing::info!(agent = %pk, "layer: {e}");
            Ok(())
        }
        result => result,
    }
}

// ---- commands ----

/// Changes the wanted layer and sends it to every computer of the lesson.
pub async fn change(
    app: &App,
    next: impl FnOnce(&WantedLayer) -> Result<WantedLayer>,
) -> Result<Vec<ActionResult>> {
    put(app, false, next).await
}

/// `again`: sends it also when it is the same, for its time has changed.
pub async fn put(
    app: &App,
    again: bool,
    next: impl FnOnce(&WantedLayer) -> Result<WantedLayer>,
) -> Result<Vec<ActionResult>> {
    let lesson_id = {
        let mut state = app.engine.state();
        let lesson = state.lesson.as_mut();
        let lesson = lesson.ok_or_else(|| AppError::new("no_lesson"))?;
        let next = next(&lesson.desired.layer)?;
        if next == lesson.desired.layer && !again {
            return Ok(Vec::new());
        }
        lesson.desired.layer = next;
        lesson.desired.layer_rev += 1;
        lesson.lesson_id
    };
    each(app, &Targets::All(AllWord::All), |pk, rpc| async move {
        keep(app, &pk, &rpc, lesson_id).await?;
        let state = app.engine.state();
        let error = state.links.get(&pk).and_then(|l| l.layer.error.as_deref());
        error.map_or(Ok(()), |code| Err(AppError::new(code)))
    })
    .await
}

pub async fn set(app: &App, edit: LayerChange) -> Result<Vec<ActionResult>> {
    if matches!(edit, LayerChange::Mode { .. } | LayerChange::Shut) {
        app.exams.check_free()?;
    }
    change(app, |want| {
        let next = changed(want.layer().cloned().unwrap_or_default(), edit)?;
        Ok(if want.layer() == Some(&next) {
            want.clone()
        } else if next == Layer::default() {
            WantedLayer::None
        } else {
            WantedLayer::Inline(next)
        })
    })
    .await
}

pub async fn clear(app: &App) -> Result<Vec<ActionResult>> {
    app.exams.check_free()?;
    change(app, |_| Ok(WantedLayer::None)).await
}

pub async fn use_template(app: &App, id: Uuid) -> Result<Vec<ActionResult>> {
    app.exams.check_free()?;
    let layer = app.db.template(id)?.layer;
    change(app, |_| Ok(WantedLayer::Template(id, layer))).await
}

#[cfg(test)]
mod tests {
    use super::*;

    fn add(list: LayerList, text: &str) -> LayerChange {
        let text = text.to_owned();
        LayerChange::Add { list, text }
    }

    fn texts(rules: &[Rule]) -> Vec<String> {
        rules.iter().map(Rule::to_string).collect()
    }

    #[test]
    fn building_a_layer() {
        use LayerList::{Allow, Block};
        let run = |layer: Layer, change| changed(layer, change).unwrap();
        let mut layer = Layer::default();
        for (list, text) in [
            (Block, "https://www.A.uz/"),
            (Block, "a.uz"),
            (Block, "b.uz/path"),
            (Allow, "c.uz"),
            (Allow, "C.uz  d.uz"),
        ] {
            layer = run(layer, add(list, text));
        }
        assert_eq!(texts(&layer.block), ["a.uz", "b.uz/path"]);
        assert_eq!(texts(&layer.allow), ["c.uz", "d.uz"]);
        // The last choice counts.
        layer = run(layer, add(Allow, "a.uz"));
        assert_eq!(texts(&layer.block), ["b.uz/path"]);
        assert_eq!(texts(&layer.allow), ["c.uz", "d.uz", "a.uz"]);
        layer = run(layer, add(Block, "c.uz d.uz"));
        assert_eq!(texts(&layer.allow), ["a.uz"]);

        for bad in [add(Allow, "a.uz/path"), add(Block, "a.uz a..uz")] {
            assert_eq!(changed(layer.clone(), bad).unwrap_err().code, "bad_rule");
        }
        let mode = LayerMode::Allowlist;
        layer = run(layer, LayerChange::Mode { mode });
        assert_eq!(layer.mode, mode);
        for (list, rule) in [
            (Block, "b.uz/path"),
            (Block, "c.uz"),
            (Block, "d.uz"),
            (Allow, "a.uz"),
        ] {
            let rule = rule.to_owned();
            layer = run(layer, LayerChange::Remove { list, rule });
        }
        assert!(layer.allow.is_empty() && layer.block.is_empty());

        let exe = |name: &str, allow| LayerChange::AllowExe {
            name: name.into(),
            allow,
        };
        let block = |name: &str| LayerChange::Exe {
            name: name.into(),
            block: true,
        };
        layer = run(run(layer, block("a.exe")), exe("A.exe", true));
        assert!(layer.block_exe.is_empty() && layer.allow_exe == ["a.exe"]);
        layer = run(layer, LayerChange::OnlyExe { on: true });
        assert!(!layer.is_strange("A.EXE") && !layer.is_strange("explorer.exe"));
        assert!(layer.is_strange("b.exe"));
        layer = run(layer, block("a.exe"));
        assert!(layer.allow_exe.is_empty() && layer.is_strange("a.exe"));
        let shut = run(run(layer.clone(), add(Allow, "a.uz")), LayerChange::Shut);
        assert!(shut.allow.is_empty() && shut.mode == LayerMode::Allowlist);

        for n in 0..LAYER_MAX_RULES {
            layer = run(layer, add(Block, &format!("s{n}.uz")));
        }
        layer.validate().unwrap();
        let error = changed(layer.clone(), add(Block, "one.more")).unwrap_err();
        assert_eq!(error.code, "too_many_rules");
        assert!(changed(layer, add(Block, "s1.uz")).is_ok());
    }

    #[test]
    fn parts_that_do_not_work() {
        let full = Effective {
            mode: LayerMode::Allowlist,
            may_allow: MayAllow::Soft,
            open_categories: vec!["games".into()],
            dev_mode: true,
        };
        let nothing = Effective {
            mode: LayerMode::Inherit,
            may_allow: MayAllow::None,
            open_categories: vec![],
            dev_mode: false,
        };
        let layer = Layer {
            mode: LayerMode::Allowlist,
            allow: vec![normalize_rule("a.uz").unwrap()],
            open_categories: vec!["games".into()],
            dev_mode: true,
            ..Layer::default()
        };
        assert!(missing_parts(&layer, &full).is_empty());
        assert_eq!(
            missing_parts(&layer, &nothing),
            [Part::Mode, Part::Allow, Part::OpenCategories, Part::DevMode]
        );
        // What was not wanted is not missing.
        assert!(missing_parts(&Layer::default(), &nothing).is_empty());
    }
}
