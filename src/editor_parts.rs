// Included into editor.rs: the left column, the centre, the right column and the popups.

// ================= samples =================
fn pick_sample(c: &C, v: &mut View, t: usize) {
    let done = v.loaded.clone();
    c.shared.samples.pick(t, format!("Choose a sample for {}", VOICE_NAMES[t]), move |s| {
        done.lock().push((t, s.path.clone()));
    });
}
/// Samples finished loading on their background thread: remember them in the project.
fn apply_loaded_samples(_c: &C, v: &mut View) {
    let list: Vec<(usize, String)> = std::mem::take(&mut *v.loaded.lock());
    for (t, path) in list {
        v.proj.tracks[t].sample_path = Some(path);
        v.proj.tracks[t].use_sample = true;
    }
}

// ================= left: the alien cameo and the sound =================
fn left_col(g: &mut Gx, c: &C, v: &mut View) {
    let (cx, cy, r) = (144.0, 282.0, 116.0);
    g.circle(cx, cy, r + 7.0, Some(ga(13)), None);
    if let Some(tex) = &v.cameo {
        let rect = g.rc(cx - r, cy - r, 2.0 * r, 2.0 * r);
        g.p.image(tex.id(), rect, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
    }
    g.circle(cx, cy, r, None, Some((G_, 1.0)));
    g.cap("Gun · lasers", 82.0, 416.0, Color32::from_rgb(0xa6, 0xff, 0x86), CT, 10.0);
    g.cap("Cigar · smoke", 208.0, 416.0, Color32::from_rgb(0xff, 0xc4, 0x8a), CT, 10.0);
    g.cap("Third eye · grace", 144.0, 434.0, Color32::from_rgb(0xcf, 0xee, 0xff), CT, 10.0);
    let soon = PillOpt { dis: true, tip: "The alien pad arrives in the next update", ..Default::default() };
    pill(g, "kp-latch", 28.0, 448.0, 62.0, 24.0, "Latch", false, soon);
    pill(g, "kp-smoke", 96.0, 448.0, 80.0, 24.0, "Tube ›", false, soon);
    pill(g, "kp-fade", 182.0, 448.0, 82.0, 24.0, &format!("Fade {:.1} s", v.proj.fade_out), false, soon);
    sound_section(g, c, v);
}

fn sound_section(g: &mut Gx, c: &C, v: &mut View) {
    let t = v.sel;
    let (x, w) = (28.0, 236.0);
    let slot = c.shared.samples.get(t);
    let picking = c.shared.samples.picking[t].load(Ordering::Relaxed);
    let using = v.proj.tracks[t].use_sample && slot.is_some();
    g.rule(x, 484.0, x + w, HAIR);
    g.circle(x + 4.0, 502.0, 4.0, Some(COLORS[t]), None);
    g.text(VOICE_NAMES[t], x + 14.0, 502.0, Fnt::Bold, 13.0, T_, L, 0.0);
    g.cap(if using { "Sample" } else { "Built-in" }, x + w, 502.0, M_, R, 10.0);
    let err = c.shared.samples.errors.lock().get(t).cloned().flatten();
    let mut fname = if picking {
        "Choosing a file…".to_string()
    } else if let Some(e) = &err {
        e.clone()
    } else if let Some(s) = &slot {
        s.name.clone()
    } else {
        "No sample loaded".into()
    };
    if fname.chars().count() > 26 {
        fname = format!("{}…", fname.chars().take(25).collect::<String>());
    }
    g.text(&fname, x, 526.0, Fnt::Sans, 12.0, if err.is_some() { RED } else if slot.is_some() { T_ } else { M_ }, L, 0.0);
    if let Some(s) = &slot {
        g.text(&format!("{:.2} s", s.data.len() as f32 / s.rate), x + 150.0, 526.0, Fnt::Mono, 11.0, M_, R, 0.0);
    }
    pill(g, "edit", x + w - 54.0, 513.0, 54.0, 24.0, "Edit", false, PillOpt { dis: true, tip: "The sample editor arrives in a later update", ..Default::default() });
    // mini waveform (click to load when empty)
    let wr = g.hit("wave", x, 544.0, w, 34.0).on_hover_text(if slot.is_some() { "Click to choose another sample" } else { "Click to choose a WAV, AIFF or MP3" });
    if let Some(s) = &slot {
        let n = s.peaks.len().max(2);
        let mut top = vec![];
        let mut bot = vec![];
        for (i, pk) in s.peaks.iter().enumerate() {
            let xx = x + i as f32 / (n - 1) as f32 * w;
            top.push(g.pt(xx, 561.0 - pk * 15.0));
            bot.push(g.pt(xx, 561.0 + pk * 15.0));
        }
        bot.reverse();
        top.extend(bot);
        g.p.add(Shape::Path(egui::epaint::PathShape { points: top, closed: true, fill: alpha(COLORS[t], 0.85), stroke: egui::epaint::PathStroke::NONE }));
    } else {
        let r = g.rc(x, 544.0, w, 34.0);
        let pts = vec![r.left_top(), r.right_top(), r.right_bottom(), r.left_bottom(), r.left_top()];
        g.p.extend(Shape::dashed_line(&pts, Stroke::new(1.0_f32, if wr.hovered() { LINE } else { HAIR }), 3.0, 4.0));
        g.text("+ Load a sample from your drive", x + w / 2.0, 561.0, Fnt::Sans, 11.5, if wr.hovered() { G_ } else { M_ }, CT, 0.0);
    }
    if wr.clicked() && !picking {
        pick_sample(c, v, t);
    }
    if pill(g, "aud", x, 590.0, 82.0, 24.0, "▶ Audition", false, PillOpt { tip: "Play this track's sound once", ..Default::default() }).clicked() {
        c.shared.audition.fetch_or(1 << t, Ordering::Relaxed);
    }
    if pill(g, "src", x + 86.0, 590.0, 72.0, 24.0, if using { "Sample" } else { "Built-in" }, using, PillOpt { tip: "Switch between the sample and the built-in sound", ..Default::default() }).clicked() {
        if slot.is_some() {
            v.proj.tracks[t].use_sample = !v.proj.tracks[t].use_sample;
        } else if !picking {
            pick_sample(c, v, t);
        }
    }
    if pill(g, "loadS", x + 162.0, 590.0, 46.0, 24.0, "Load", false, PillOpt { dis: picking, tip: "Choose a sample from your drive", ..Default::default() }).clicked() {
        pick_sample(c, v, t);
    }
    if pill(g, "rm", x + 212.0, 590.0, 24.0, 24.0, "×", false, PillOpt { dis: slot.is_none(), tip: "Forget the sample and use the built-in sound", ..Default::default() }).clicked() {
        c.shared.samples.clear(t);
        v.proj.tracks[t].sample_path = None;
        v.proj.tracks[t].use_sample = false;
    }
    let pan = c.params.tracks[t].pan.value();
    let pv = if pan.abs() < 0.01 { "centre".to_string() } else if pan < 0.0 { format!("{:.0}% L", -pan * 100.0) } else { format!("{:.0}% R", pan * 100.0) };
    param_line(g, c, &c.params.tracks[t].pan, &format!("pan{t}"), x, 630.0, w, "Pan", &pv, G_, "Left / right in the mix. Double-click: centre");
}

// ================= centre: the astrolabe, jam pills, track / steps / song =================
fn centre(g: &mut Gx, c: &C, v: &mut View) {
    let (cx, cy, disc) = (500.0, 330.0, 166.0);
    g.circle(cx, cy, disc, Some(Color32::from_rgba_unmultiplied(10, 13, 36, 140)), Some((LINE, 1.0)));
    for k in 0..72 {
        let a = k as f32 / 72.0 * TAU;
        let l = if k % 6 == 0 { 7.0 } else { 3.0 };
        g.line(cx + a.cos() * (disc - l), cy + a.sin() * (disc - l), cx + a.cos() * disc, cy + a.sin() * disc, ga(128), 1.0);
    }
    let tick = c.shared.scene_tick.load(Ordering::Relaxed);
    let any_solo = c.params.tracks.iter().any(|p| p.solo.value());
    let scene = *v.proj.scene();
    let mut dots: Vec<(usize, usize, f32, f32)> = vec![];
    for t in 0..NUM_TRACKS {
        let tr = &scene.tracks[t];
        let n = tr.n();
        let rr = disc - 17.0 - t as f32 * 12.6;
        let col = COLORS[t];
        let is_sel = t == v.sel;
        let q = c.params.tracks[t].mute.value() || (any_solo && !c.params.tracks[t].solo.value());
        let cur = if tick >= 0 { (tick as usize) % n } else { usize::MAX };
        g.circle(cx, cy, rr, None, Some((if is_sel { alpha(col, 0.55) } else { ga(36) }, if is_sel { 1.2 } else { 1.0 })));
        let mut pts = vec![];
        for k in 0..n {
            let a = k as f32 / n as f32 * TAU - FRAC_PI_2;
            let (px, py) = (cx + a.cos() * rr, cy + a.sin() * rr);
            dots.push((t, k, px, py));
            if tr.hits[k] {
                pts.push((px, py));
            }
        }
        if pts.len() > 2 {
            g.poly(&pts, alpha(col, if q { 0.08 } else if is_sel { 0.85 } else { 0.3 }), 1.2, true);
        }
        let fade = if q { 0.25 } else { 1.0 };
        for k in 0..n {
            let (_, _, px, py) = dots[dots.len() - n + k];
            let now = cur == k;
            if tr.hits[k] {
                let sz = (if is_sel { 4.6 } else { 3.4 }) * if now { 1.25 } else { 1.0 } * (0.75 + 0.25 * tr.vel[k]);
                let a = fade * if tr.prob[k] < 1.0 { 0.5 } else { 1.0 };
                g.circle(px, py, sz, Some(alpha(col, a)), None);
                if tr.rat[k] > 1 {
                    g.circle(px, py, sz + 2.4, None, Some((alpha(col, a), 1.0)));
                }
                if now {
                    g.circle(px, py, sz + 2.6, None, Some((CREAMY, 1.3)));
                }
            } else {
                g.circle(px, py, if is_sel { 2.1 } else { 1.3 }, Some(if is_sel { Color32::from_rgba_unmultiplied(236, 230, 212, (140.0 * fade) as u8) } else { Color32::from_rgba_unmultiplied(150, 160, 210, (90.0 * fade) as u8) }), None);
            }
        }
    }
    if tick >= 0 {
        let a = (tick % 16) as f32 / 16.0 * TAU - FRAC_PI_2;
        g.line(cx, cy, cx + a.cos() * (disc - 4.0), cy + a.sin() * (disc - 4.0), Color32::from_rgba_unmultiplied(255, 246, 216, 64), 1.0);
    }
    // clicking a dot adds or deletes a hit
    let hub = 44.0;
    let dr = g.hit("disc", cx - disc, cy - disc, disc * 2.0, disc * 2.0);
    if let Some((px, py)) = g.pointer() {
        let dist = ((px - cx).powi(2) + (py - cy).powi(2)).sqrt();
        if dist < disc && dist > hub + 4.0 && dr.hovered() {
            let best = dots.iter().map(|d| (*d, ((d.2 - px).powi(2) + (d.3 - py).powi(2)).sqrt())).min_by(|a, b| a.1.partial_cmp(&b.1).unwrap());
            if let Some(((t, k, x, y), d)) = best {
                if d < 7.5 {
                    g.circle(x, y, 7.5, None, Some((T_, 1.0)));
                    let on = scene.tracks[t].hits[k];
                    egui::show_tooltip_at_pointer(g.ui.ctx(), g.ui.layer_id(), Id::new("dot-tip"), |ui| {
                        ui.label(format!("{}, step {}: click to {} a hit", VOICE_NAMES[t], k + 1, if on { "delete" } else { "add" }));
                    });
                    if dr.clicked() {
                        v.sel = t;
                        v.push_undo();
                        v.tp(t).toggle(k);
                    }
                }
            }
        }
    }
    let t = v.sel;
    let tr = scene.tracks[t];
    g.circle(cx, cy, hub, Some(DARK), Some((G_, 1.0)));
    g.cap(VOICE_NAMES[t], cx, cy - 17.0, M_, CT, 9.0);
    g.text(&if tr.edited { "edited".to_string() } else { format!("E({},{})", tr.pulses, tr.steps) }, cx, cy + 1.0, Fnt::Mono, 15.0, T_, CT, 0.0);
    g.cap(&format!("rot {}", tr.rotate), cx, cy + 19.0, M_, CT, 9.0);
    // jam pills
    let mut x = 500.0 - (70.0 + 76.0 + 78.0 + 70.0 + 18.0) / 2.0;
    let fill_on = c.shared.holds() & HOLD_FILL != 0;
    let r = pill(g, "fill", x, 512.0, 70.0, 26.0, "Fill", fill_on, PillOpt { tip: "Hold for a busier variation of every track, with rolls at the end of each bar", ..Default::default() });
    learnable(g, v, &r, "fill", x, 512.0, 70.0, 26.0);
    if r.is_pointer_button_down_on() && g.ui.input(|i| i.pointer.primary_down()) {
        v.gui_holds |= HOLD_FILL;
    }
    x += 76.0;
    let r = pill(g, "mutate", x, 512.0, 76.0, 26.0, "Mutate", false, PillOpt { tip: "Change the selected track a little, keeping its groove", ..Default::default() });
    learnable(g, v, &r, "mutate", x, 512.0, 76.0, 26.0);
    if r.clicked() {
        do_mutate(v);
    }
    x += 82.0;
    let r = pill(g, "suggest", x, 512.0, 78.0, 26.0, "Suggest", false, PillOpt { tip: "Find a pattern for the selected track that fits around the others", ..Default::default() });
    learnable(g, v, &r, "suggest", x, 512.0, 78.0, 26.0);
    if r.clicked() {
        do_suggest(v);
    }
    x += 84.0;
    let r = pill(g, "undo", x, 512.0, 70.0, 26.0, "Undo", false, PillOpt { tip: "Undo the last pattern change (also ⌘Z)", ..Default::default() });
    learnable(g, v, &r, "undo", x, 512.0, 70.0, 26.0);
    if r.clicked() {
        undo(v);
    }
    g.rule(290.0, 552.0, 710.0, HAIR);
    bottom_tabs(g, c, v);
}

fn bottom_tabs(g: &mut Gx, c: &C, v: &mut View) {
    let t = v.sel;
    let mut x = 290.0;
    for (tab, l, tip) in [(Tab::Track, "Track", "Hits, steps, rotate and sound"), (Tab::Steps, "Steps", "Velocity, chance and rolls per step"), (Tab::Song, "Song", "Play scenes in order")] {
        let w = g.cap(l, x, 570.0, if v.tab == tab { G_ } else { M_ }, L, 10.0) + 4.0;
        if g.hit(("tab", l), x - 4.0, 560.0, w + 8.0, 20.0).on_hover_text(tip).clicked() {
            v.tab = tab;
        }
        if v.tab == tab {
            g.rule(x, 580.0, x + w - 4.0, G_);
        }
        x += w + 22.0;
    }
    let small = PillOpt { size: 10.5, ..Default::default() };
    if v.tab != Tab::Song {
        if pill(g, "clear", 548.0, 560.0, 46.0, 20.0, "Clear", false, PillOpt { tip: "Empty this track's pattern in this scene", ..small }).clicked() {
            v.push_undo();
            v.tp(t).clear();
        }
        if pill(g, "save", 598.0, 560.0, 44.0, 20.0, "Save", false, PillOpt { tip: "Save this track's pattern to your library", ..small }).clicked() {
            let tp = *v.tp(t);
            let n = if tp.edited { "edited".to_string() } else { format!("E({},{})", tp.pulses, tp.steps) };
            let sp = SavedPattern { name: format!("{} · {}", VOICE_NAMES[t], n), from: VOICE_NAMES[t].into(), pulses: tp.pulses, steps: tp.steps, rotate: tp.rotate, custom: if tp.edited { Some(tp.hits[..tp.n()].to_vec()) } else { None }, vel: tp.vel.to_vec(), pat: Some(tp) };
            match patterns::library_dir().ok_or_else(|| "No home folder".to_string()).and_then(|d| patterns::save(&d, &sp)) {
                Ok(_) => v.flash("Saved to your pattern library (Documents › Euclid Eight)"),
                Err(e) => v.flash(format!("Couldn't save: {e}")),
            }
        }
        if pill(g, "load", 646.0, 560.0, 64.0, 20.0, "Load ›", v.load_open, PillOpt { tip: "Load a saved pattern onto this track", ..small }).clicked() {
            v.load_open = !v.load_open;
            if v.load_open {
                v.library = patterns::library_dir().map(|d| patterns::list(&d)).unwrap_or_default();
            }
        }
    }
    match v.tab {
        Tab::Track => {
            let cw = 124.0;
            let cell = |col: usize, row: usize| (290.0 + col as f32 * (cw + 24.0), 598.0 + row as f32 * 50.0);
            let tp = *v.tp(t);
            let n = tp.n() as i32;
            let shape_slider = |g: &mut Gx, v: &mut View, id: &str, (x, y): (f32, f32), label: &str, val: String, cur: i32, lo: i32, hi: i32| -> Option<i32> {
                let frac = if hi > lo { (cur - lo) as f32 / (hi - lo) as f32 } else { 0.0 };
                match hline(g, (id, t), x, y, cw, label, &val, frac, G_, "") {
                    Slide::Begin(f) => {
                        v.push_undo();
                        Some(lo + (f * (hi - lo) as f32).round() as i32)
                    }
                    Slide::Set(f) => Some(lo + (f * (hi - lo) as f32).round() as i32),
                    _ => None,
                }
            };
            if let Some(p) = shape_slider(g, v, "hits", cell(0, 0), "Hits", format!("{} / {}", tp.pulses, tp.steps), tp.pulses, 0, n) {
                if p != tp.pulses || tp.edited {
                    v.tp(t).set_shape(p, tp.steps, tp.rotate);
                }
            }
            if let Some(s) = shape_slider(g, v, "steps", cell(1, 0), "Steps", format!("{}", tp.steps), tp.steps, 1, 32) {
                if s != tp.steps {
                    v.tp(t).set_shape(tp.pulses.min(s), s, tp.rotate.min(s - 1));
                }
            }
            if let Some(r) = shape_slider(g, v, "rot", cell(2, 0), "Rotate", format!("{}", tp.rotate), tp.rotate, 0, n - 1) {
                if r != tp.rotate {
                    v.tp(t).set_shape(tp.pulses, tp.steps, r);
                }
            }
            let p = &c.params.tracks[t];
            let (x, y) = cell(0, 1);
            param_line(g, c, &p.level, &format!("lvl{t}"), x, y, cw, "Volume", &format!("{:.0}%", p.level.value() * 100.0), G_, "Loudness of this track. Double-click: 80%");
            let (x, y) = cell(1, 1);
            param_line(g, c, &p.tune, &format!("tune{t}"), x, y, cw, "Pitch", &format!("{:+.0} st", p.tune.value()), G_, "Tune up or down. Double-click: 0");
            let (x, y) = cell(2, 1);
            param_line(g, c, &p.decay, &format!("dec{t}"), x, y, cw, "Length", &format!("{:.0}%", p.decay.value() * 100.0), G_, "How long each hit rings out");
        }
        Tab::Steps => steps_lane(g, c, v, t),
        Tab::Song => song_list(g, c, v),
    }
}

fn steps_lane(g: &mut Gx, c: &C, v: &mut View, t: usize) {
    let small = PillOpt { size: 10.5, ..Default::default() };
    for (i, (ln, l, tip)) in [(Lane::Vel, "Velocity", "How hard each hit plays"), (Lane::Prob, "Chance", "How often each hit plays: 100% always, 50% half the time"), (Lane::Rat, "Rolls", "Click a step: 1, 2, 3 or 4 quick repeats")].into_iter().enumerate() {
        if pill(g, ("lane", i), 290.0 + i as f32 * 80.0, 592.0, 74.0, 20.0, l, v.lane == ln, PillOpt { tip, ..small }).clicked() {
            v.lane = ln;
        }
    }
    let tp = *v.tp(t);
    let n = tp.n();
    let (lx, ly, lw, lh) = (290.0, 620.0, 420.0, 78.0);
    let bw = (lw - (n - 1) as f32 * 3.0) / n as f32;
    let col = COLORS[t];
    let tick = c.shared.scene_tick.load(Ordering::Relaxed);
    let cur = if tick >= 0 { tick as usize % n } else { usize::MAX };
    g.rule(lx, ly + lh / 2.0, lx + lw, ga(20));
    g.rule(lx, ly + lh, lx + lw, LINE);
    for k in 0..n {
        let bx = lx + k as f32 * (bw + 3.0);
        let on = tp.hits[k];
        let tip = if !on {
            format!("Step {} has no hit", k + 1)
        } else {
            match v.lane {
                Lane::Vel => format!("Step {}: velocity {}. Drag up or down", k + 1, (tp.vel[k] * 127.0).round()),
                Lane::Prob => format!("Step {}: plays {:.0}% of the time. Drag up or down", k + 1, tp.prob[k] * 100.0),
                Lane::Rat => format!("Step {}: {} {}. Click to change", k + 1, tp.rat[k], if tp.rat[k] > 1 { "quick repeats" } else { "hit" }),
            }
        };
        let resp = g.hit(("lanebar", k), bx, ly, bw, lh).on_hover_text(tip);
        match v.lane {
            Lane::Vel | Lane::Prob => {
                let val = if v.lane == Lane::Vel { tp.vel[k] } else { tp.prob[k] };
                let bh = if on { (lh - 4.0) * val } else { 2.0 }.max(2.0);
                let c2 = if on { alpha(col, if v.lane == Lane::Prob { 0.35 + 0.65 * val } else { 0.9 }) } else { ga(30) };
                g.fill_rr(bx, ly + lh - bh, bw, bh, 2.0, c2);
                if on && v.lane == Lane::Prob && bw > 16.0 {
                    g.text(&format!("{:.0}", val * 100.0), bx + bw / 2.0, ly + lh - 8.0, Fnt::Mono, 8.0, Color32::from_rgb(0x14, 0x11, 0x0a), CT, 0.0);
                }
                if on && (resp.dragged() || resp.drag_started() || resp.clicked()) {
                    if let Some(p) = resp.interact_pointer_pos() {
                        if resp.drag_started() || resp.clicked() {
                            v.push_undo();
                        }
                        let y = g.inv(p).1;
                        let nv = ((ly + lh - y) / (lh - 4.0)).clamp(if v.lane == Lane::Prob { 0.0 } else { 0.05 }, 1.0);
                        let lane = v.lane;
                        let tpm = v.tp(t);
                        if lane == Lane::Vel {
                            tpm.vel[k] = nv;
                        } else {
                            tpm.prob[k] = (nv * 20.0).round() / 20.0;
                        }
                    }
                }
            }
            Lane::Rat => {
                if on {
                    for j in 0..tp.rat[k] {
                        let bh = (lh - 12.0) / 4.0 - 3.0;
                        g.fill_rr(bx, ly + lh - (j as f32 + 1.0) * (bh + 3.0), bw, bh, 2.0, alpha(col, 0.9));
                    }
                    if resp.clicked() {
                        v.push_undo();
                        let tpm = v.tp(t);
                        tpm.rat[k] = tpm.rat[k] % 4 + 1;
                    }
                } else {
                    g.fill_rr(bx, ly + lh - 2.0, bw, 2.0, 0.0, ga(30));
                }
            }
        }
        if k == cur {
            g.fill_rr(bx, ly + lh + 3.0, bw, 2.0, 1.0, CREAMY);
        }
    }
}

fn song_list(g: &mut Gx, c: &C, v: &mut View) {
    let bars = v.proj.song_bars();
    let n = v.proj.chain.len();
    g.text(&if n > 0 { format!("{n} entries · {bars} bars") } else { "Scenes in order, each repeated".into() }, 710.0, 570.0, Fnt::Sans, 10.5, M_, R, 0.0);
    let from = v.proj.song_from.min(n.saturating_sub(1));
    let playing = is_playing(c);
    let chain_pos = c.shared.chain_pos.load(Ordering::Relaxed);
    let small = PillOpt { size: 10.0, ..Default::default() };
    let mut remove = None;
    for i in 0..n.min(MAX_CHAIN) {
        let e = v.proj.chain[i];
        let (x, y) = (290.0 + (i / 4) as f32 * 142.0, 592.0 + (i % 4) as f32 * 22.0);
        let sc = v.proj.scenes[e.scene];
        let now = v.proj.chain_on && playing && chain_pos == i;
        let start = !playing && v.proj.chain_on && from == i;
        let tip = match sc {
            Some(s) => format!("Scene {:02}: {} bar{} ×{}. Click to {}", e.scene + 1, s.len, if s.len > 1 { "s" } else { "" }, e.repeats, if playing { "jump here" } else { "start the song here" }),
            None => "That scene is empty".into(),
        };
        let resp = g.hit(("crow", i), x, y, 70.0, 20.0).on_hover_text(tip);
        if now {
            g.fill_rr(x, y, 136.0, 20.0, 10.0, ga(51));
        } else if resp.hovered() {
            g.fill_rr(x, y, 136.0, 20.0, 10.0, ga(18));
        }
        g.stroke_rr(x, y, 136.0, 20.0, 10.0, if start { MINT } else { HAIR }, 1.0);
        g.text(&format!("{} sc {:02}", if start { "▶".to_string() } else { format!("{}.", i + 1) }, e.scene + 1), x + 8.0, y + 10.5, Fnt::Mono, 10.5, if sc.is_some() { T_ } else { RED }, L, 0.0);
        g.text(&format!("×{}", e.repeats), x + 82.0, y + 10.5, Fnt::Mono, 10.5, G_, R, 0.0);
        if resp.clicked() && sc.is_some() {
            v.proj.chain_on = true;
            if playing {
                c.shared.chain_jump.store(i as i32, Ordering::Relaxed);
                if e.scene != v.proj.cur {
                    c.shared.request.store(e.scene as i32, Ordering::Relaxed);
                }
                v.flash(format!("Song jumps to entry {}", i + 1));
            } else {
                v.proj.song_from = i;
                launch_scene(c, v, e.scene);
            }
        }
        if pill(g, ("cn-", i), x + 86.0, y + 2.0, 15.0, 16.0, "−", false, PillOpt { tip: "Fewer repeats", ..small }).clicked() {
            v.proj.chain[i].repeats = e.repeats.saturating_sub(1).max(1);
        }
        if pill(g, ("cn+", i), x + 102.0, y + 2.0, 15.0, 16.0, "+", false, PillOpt { tip: "More repeats", ..small }).clicked() {
            v.proj.chain[i].repeats = (e.repeats + 1).min(16);
        }
        if pill(g, ("cdel", i), x + 119.0, y + 2.0, 15.0, 16.0, "×", false, PillOpt { tip: "Remove from the song", ..small }).clicked() {
            remove = Some(i);
        }
    }
    if let Some(i) = remove {
        v.proj.chain.remove(i);
        if v.proj.song_from >= v.proj.chain.len() {
            v.proj.song_from = 0;
        }
    }
    if n == 0 {
        g.text("Empty: pick a scene above, then press Add.", 290.0, 610.0, Fnt::Sans, 11.5, M_, L, 0.0);
    }
    let cur = v.proj.cur;
    if pill(g, "cadd", 290.0, 684.0, 140.0, 22.0, &format!("+ Add scene {:02}", cur + 1), false, PillOpt { dis: n >= MAX_CHAIN, tip: "Add the current scene to the end of the song", ..small }).clicked() {
        v.proj.chain.push(ChainEntry { scene: cur, repeats: 1 });
    }
    if pill(g, "cclr", 436.0, 684.0, 80.0, 22.0, "Clear all", false, PillOpt { dis: n == 0, tip: "Empty the song", ..small }).clicked() {
        v.proj.chain.clear();
        v.proj.song_from = 0;
    }
}

// ================= right: voices ledger, or effects & sends =================
fn right_tabs(g: &mut Gx, c: &C, v: &mut View) {
    let mut x = 744.0;
    for (eff, l) in [(false, "Voices"), (true, "Effects & sends")] {
        let w = g.cap(l, x, 172.0, if v.effects == eff { G_ } else { M_ }, L, 10.0) + 4.0;
        if g.hit(("vt", l), x - 4.0, 162.0, w + 8.0, 20.0).clicked() {
            v.effects = eff;
        }
        x += w + 22.0;
    }
    let all = c.params.tracks.iter().all(|p| p.mute.value());
    let r = pill(g, "muteall", 1050.0, 160.0, 86.0, 24.0, if all { "Unmute all" } else { "Mute all" }, all, PillOpt { col: Some(RED), size: 10.5, tip: if all { "Bring back the tracks that were playing before" } else { "Mute every track at once (right-click to assign a key)" }, ..Default::default() });
    learnable(g, v, &r, "muteall", 1050.0, 160.0, 86.0, 24.0);
    if r.clicked() {
        mute_all(c, v);
    }
    g.rule(740.0, 190.0, 1136.0, LINE);
}

fn small_toggle(g: &mut Gx, id: impl std::hash::Hash, x: f32, y: f32, label: &str, on: bool, col: Color32, tip: &str) -> Response {
    let r = g.hit(id, x - 12.0, y - 10.0, 24.0, 20.0).on_hover_text(tip);
    if on {
        g.fill_rr(x - 12.0, y - 10.0, 24.0, 20.0, 10.0, alpha(col, 0.18));
    } else if r.hovered() {
        g.fill_rr(x - 12.0, y - 10.0, 24.0, 20.0, 10.0, ga(18));
    }
    g.cap(label, x, y, if on { col } else { M_ }, CT, 10.0);
    r
}

fn voices(g: &mut Gx, c: &C, v: &mut View) {
    right_tabs(g, c, v);
    for t in 0..NUM_TRACKS {
        track_row(g, c, v, t, 192.0 + t as f32 * 64.5);
    }
}

fn track_row(g: &mut Gx, c: &C, v: &mut View, t: usize, y: f32) {
    let (x, w) = (740.0, 396.0);
    let tp = *v.tp(t);
    let p = &c.params.tracks[t];
    let any_solo = c.params.tracks.iter().any(|q| q.solo.value());
    let quiet = p.mute.value() || (any_solo && !p.solo.value());
    let is_sel = v.sel == t;
    if is_sel {
        for i in 0..20 {
            g.fill_rr(x + i as f32 * w / 20.0, y, w / 20.0 + 0.5, 63.0, 0.0, ga((26.0 * (1.0 - i as f32 / 20.0)) as u8));
        }
    }
    g.rule(x, y + 63.5, x + w, HAIR);
    let fade = if quiet { 0.42 } else { 1.0 };
    if g.hit(("name", t), x, y + 4.0, 230.0, 24.0).on_hover_text(format!("Select this track (or press {})", t + 1)).clicked() {
        v.sel = t;
    }
    g.circle(x + 12.0, y + 17.0, 4.0, Some(alpha(COLORS[t], fade)), None);
    let mut tx = x + 24.0 + g.text(VOICE_NAMES[t], x + 24.0, y + 17.0, if is_sel { Fnt::Bold } else { Fnt::Sans }, 12.5, alpha(T_, fade), L, 0.0) + 8.0;
    let src = if v.proj.tracks[t].use_sample {
        c.shared.samples.get(t).map(|s| s.name.clone()).unwrap_or_else(|| "built-in".into())
    } else {
        "built-in".into()
    };
    let src = if src.chars().count() > 16 { format!("{}…", src.chars().take(15).collect::<String>()) } else { src };
    tx += g.text(&src, tx, y + 17.5, Fnt::Sans, 10.5, alpha(M_, fade), L, 0.0) + 8.0;
    if tp.edited {
        g.cap("edited", tx, y + 17.5, G_, L, 8.5);
    }
    let n = tp.n();
    let cell = ((372.0 - 3.0 * (n as f32 - 1.0)) / n as f32).min(17.0);
    let tick = c.shared.scene_tick.load(Ordering::Relaxed);
    let cur = if tick >= 0 { tick as usize % n } else { usize::MAX };
    for k in 0..n {
        let px = x + 12.0 + k as f32 * (cell + 3.0);
        let cy = y + 44.0;
        let on = tp.hits[k];
        let resp = g.hit(("pad", t, k), px, cy - cell / 2.0, cell, cell).on_hover_text(if on {
            format!("Step {}: click to delete, drag up/down for velocity ({})", k + 1, (tp.vel[k] * 127.0).round())
        } else {
            format!("Step {}: click to add a hit", k + 1)
        });
        let (ccx, rr) = (px + cell / 2.0, cell / 2.0);
        if on {
            let a = fade * if tp.prob[k] < 1.0 { 0.5 } else { 1.0 };
            g.circle(ccx, cy, rr * (0.62 + 0.38 * tp.vel[k]), Some(alpha(COLORS[t], a)), None);
            if tp.rat[k] > 1 {
                g.circle(ccx, cy, rr - 0.5, None, Some((alpha(COLORS[t], a), 1.0)));
            }
        } else {
            g.circle(ccx, cy, rr - 0.5, if resp.hovered() { Some(ga(20)) } else { None }, Some((ga((61.0 * fade) as u8), 1.0)));
        }
        if cur == k {
            g.circle(ccx, cy, rr + 2.0, None, Some((CREAMY, 1.2)));
        }
        if resp.drag_started() && on {
            v.push_undo();
        }
        if resp.dragged() && on {
            let dy = resp.drag_delta().y / g.s;
            let tpm = v.tp(t);
            tpm.vel[k] = (tpm.vel[k] - dy / 60.0).clamp(0.05, 1.0);
        }
        if resp.clicked() {
            v.sel = t;
            v.push_undo();
            v.tp(t).toggle(k);
        }
    }
    let has_sends = (0..NUM_FX).any(|f| p.send(f).value() > 0.0);
    let fx_on = v.proj.tracks[t].fx_on;
    let list: Vec<String> = (0..NUM_FX).filter(|&f| p.send(f).value() > 0.0).map(|f| format!("{} {:.0}%", FX_FULL[f].to_lowercase(), p.send(f).value() * 100.0)).collect();
    let tip = if !has_sends { "No effect sends yet: set them in Effects & sends".to_string() } else if fx_on { format!("Effects on ({}). Click to switch off", list.join(", ")) } else { format!("Effects off. Click to switch on ({})", list.join(", ")) };
    let r = small_toggle(g, ("fx", t), x + w - 84.0, y + 17.0, "FX", has_sends && fx_on, G_, &tip);
    learnable(g, v, &r, &format!("fx{t}"), x + w - 96.0, y + 7.0, 24.0, 20.0);
    if r.clicked() {
        if has_sends {
            v.proj.tracks[t].fx_on = !fx_on;
        } else {
            v.flash(format!("{} has no effect sends yet: set them in Effects & sends", VOICE_NAMES[t]));
        }
    }
    if has_sends && !fx_on {
        g.line(x + w - 94.0, y + 22.0, x + w - 74.0, y + 12.0, RED, 1.2);
    }
    let r = small_toggle(g, ("mute", t), x + w - 50.0, y + 17.0, "M", p.mute.value(), RED, "Mute (right-click to assign a key)");
    learnable(g, v, &r, &format!("mute{t}"), x + w - 62.0, y + 7.0, 24.0, 20.0);
    if r.clicked() {
        set_bool(c, &p.mute, !p.mute.value());
    }
    let r = small_toggle(g, ("solo", t), x + w - 16.0, y + 17.0, "S", p.solo.value(), G_, "Solo");
    learnable(g, v, &r, &format!("solo{t}"), x + w - 28.0, y + 7.0, 24.0, 20.0);
    if r.clicked() {
        set_bool(c, &p.solo, !p.solo.value());
    }
}

fn knob(g: &Gx, cx: f32, cy: f32, val: f32, col: Color32, hot: bool, r: f32) {
    g.circle(cx, cy, r, Some(if hot { ga(90) } else { Color32::from_rgba_unmultiplied(10, 13, 36, 150) }), Some((LINE, 1.0)));
    let a0 = -PI * 1.25;
    if val > 0.0 {
        g.arc(cx, cy, r, a0, a0 + val * PI * 1.5, col, 2.2);
    }
    let a = a0 + val * PI * 1.5;
    g.line(cx + a.cos() * r * 0.25, cy + a.sin() * r * 0.25, cx + a.cos() * (r - 2.0), cy + a.sin() * (r - 2.0), T_, 1.3);
}

fn effects(g: &mut Gx, c: &C, v: &mut View) {
    right_tabs(g, c, v);
    let (c0, cw) = (850.0, 38.0);
    let sx = c0 + 6.0 * cw + 14.0;
    g.cap("Sends", 744.0, 206.0, M_, L, 10.0);
    for f in 0..NUM_FX {
        let cx = c0 + f as f32 * cw;
        let sel = v.fx_sel == f;
        let r = g.hit(("fxh", f), cx - 17.0, 196.0, 34.0, 20.0).on_hover_text(format!("{}: show its controls below", FX_FULL[f]));
        if sel {
            g.fill_rr(cx - 17.0, 196.0, 34.0, 20.0, 10.0, alpha(FX_COL[f], 0.22));
        }
        let killed = !c.params.fx.on(f);
        g.cap(FX_SHORT[f], cx, 206.0, if sel { T_ } else if killed { alpha(RED, 0.8) } else { M_ }, CT, 9.0);
        if r.clicked() {
            v.fx_sel = f;
        }
    }
    g.cap("Stut", sx, 206.0, M_, CT, 9.0);
    let holds = c.shared.holds();
    for t in 0..NUM_TRACKS {
        let y = 232.0 + t as f32 * 22.0;
        let p = &c.params.tracks[t];
        g.circle(748.0, y, 3.5, Some(COLORS[t]), None);
        g.text(VOICE_NAMES[t], 758.0, y, if v.sel == t { Fnt::Bold } else { Fnt::Sans }, 11.0, T_, L, 0.0);
        let dim = if v.proj.tracks[t].fx_on { 1.0 } else { 0.35 };
        for f in 0..NUM_FX {
            let cx = c0 + f as f32 * cw;
            let id = format!("throw{t}-{f}");
            let sp = p.send(f);
            let resp = g.hit(&id, cx - 12.0, y - 11.0, 24.0, 22.0).on_hover_text(format!(
                "{} → {}: {:.0}%. Drag up/down to set, hold still to throw, double-click for 0",
                VOICE_NAMES[t],
                FX_FULL[f].to_lowercase(),
                sp.value() * 100.0
            ));
            learnable(g, v, &resp, &id, cx - 12.0, y - 11.0, 24.0, 22.0);
            // hold still: throw; drag: set the send
            let pressing = resp.is_pointer_button_down_on() && g.ui.input(|i| i.pointer.primary_down());
            if pressing && !resp.dragged() {
                v.gui_holds |= hold_throw(t, f);
            }
            if resp.drag_started() {
                c.setter.begin_set_parameter(sp);
            }
            if resp.dragged() {
                let dy = resp.drag_delta().y / g.s;
                c.setter.set_parameter(sp, (sp.value() - dy / 90.0).clamp(0.0, 1.0));
            }
            if resp.drag_stopped() {
                c.setter.end_set_parameter(sp);
            }
            if resp.double_clicked() {
                c.setter.begin_set_parameter(sp);
                c.setter.set_parameter(sp, 0.0);
                c.setter.end_set_parameter(sp);
            }
            knob(g, cx, y, sp.value(), alpha(FX_COL[f], dim), holds & hold_throw(t, f) != 0, 8.5);
        }
        let st = v.proj.tracks[t].stut;
        let r = g.hit(("stut", t), sx - 10.0, y - 9.0, 20.0, 18.0).on_hover_text(if st { format!("{} is grabbed by Stutter. Click to leave it out", VOICE_NAMES[t]) } else { format!("Click so Stutter grabs {}", VOICE_NAMES[t]) });
        g.circle(sx, y, 6.5, if st { Some(G_) } else { None }, Some((if st { G_ } else { LINE }, 1.0)));
        if r.clicked() {
            v.proj.tracks[t].stut = !st;
        }
    }
    g.text("Knobs: drag to set · hold still to throw · right-click to assign a key", 744.0, 412.0, Fnt::Sans, 10.0, M_, L, 0.0);
    g.rule(740.0, 424.0, 1136.0, LINE);
    fx_detail(g, c, v);
    stutter_section(g, c, v);
}

fn xy_pad(g: &mut Gx, id: &str, x: f32, y: f32, w: f32, h: f32, xv: f32, yv: f32, col: Color32, xl: &str, yl: &str) -> Option<(f32, f32, bool, bool)> {
    g.fill_rr(x, y, w, h, 8.0, Color32::from_rgba_unmultiplied(10, 13, 36, 140));
    g.stroke_rr(x, y, w, h, 8.0, LINE, 1.0);
    for i in 1..4 {
        g.rule(x + 4.0, y + h * i as f32 / 4.0, x + w - 4.0, ga(20));
        g.line(x + w * i as f32 / 4.0, y + 4.0, x + w * i as f32 / 4.0, y + h - 4.0, ga(20), 1.0);
    }
    let px = x + 6.0 + (w - 12.0) * xv;
    let py = y + h - 6.0 - (h - 12.0) * yv;
    g.line(px, y + 3.0, px, y + h - 3.0, alpha(col, 0.5), 1.0);
    g.line(x + 3.0, py, x + w - 3.0, py, alpha(col, 0.5), 1.0);
    g.circle(px, py, 7.0, Some(col), Some((T_, 1.2)));
    g.cap(&format!("{xl} →"), x + w - 6.0, y + h - 9.0, M_, R, 8.0);
    g.cap(&format!("↑ {yl}"), x + 6.0, y + 10.0, M_, L, 8.0);
    let resp = g.hit(id, x, y, w, h).on_hover_text(format!("Drag: {} left–right, {} up–down", xl.to_lowercase(), yl.to_lowercase()));
    if resp.dragged() || resp.drag_started() || resp.clicked() || resp.drag_stopped() {
        let p = resp.interact_pointer_pos()?;
        let (dx, dy) = g.inv(p);
        return Some((((dx - x - 6.0) / (w - 12.0)).clamp(0.0, 1.0), ((y + h - 6.0 - dy) / (h - 12.0)).clamp(0.0, 1.0), resp.drag_started() || resp.clicked() && !resp.dragged(), resp.drag_stopped() || resp.clicked()));
    }
    None
}

/// Set two parameters from an XY pad gesture.
fn xy_set<A: Param, B: Param>(c: &C, a: &A, b: &B, fa: f32, fb: f32, begin: bool, end: bool) {
    if begin {
        c.setter.begin_set_parameter(a);
        c.setter.begin_set_parameter(b);
    }
    c.setter.set_parameter_normalized(a, fa);
    c.setter.set_parameter_normalized(b, fb);
    if end {
        c.setter.end_set_parameter(a);
        c.setter.end_set_parameter(b);
    }
}

fn fx_detail(g: &mut Gx, c: &C, v: &mut View) {
    let f = v.fx_sel;
    let fx = &c.params.fx;
    let col = FX_COL[f];
    let on = fx.on(f);
    g.text(FX_FULL[f], 744.0, 446.0, Fnt::Arc, 15.0, if on { G_ } else { M_ }, L, 1.0);
    let r = pill(g, ("kill", f), 906.0, 434.0, 52.0, 22.0, if on { "Kill" } else { "Killed" }, !on, PillOpt { col: Some(RED), size: 10.5, tip: if on { "Silence this effect at once (right-click to assign a key)" } else { "Bring this effect back" }, ..Default::default() });
    learnable(g, v, &r, &format!("kill{f}"), 906.0, 434.0, 52.0, 22.0);
    if r.clicked() {
        set_bool(c, fx.on_param(f), !on);
    }
    if let Some(fp) = fx.freeze_param(f) {
        let fr = fp.value();
        let r = pill(g, ("freeze", f), 962.0, 434.0, 58.0, 22.0, "Freeze", fr, PillOpt { col: Some(Color32::from_rgb(0x7a, 0xb8, 0xd8)), size: 10.5, tip: if f == 0 { "Hold the echoes going round forever; new hits stay out" } else { "Hold the current cloud of grains; new hits stay out" }, ..Default::default() });
        learnable(g, v, &r, &format!("freeze{f}"), 962.0, 434.0, 58.0, 22.0);
        if r.clicked() {
            set_bool(c, fp, !fr);
        }
    }
    let (xx, yy, ww) = (744.0, 466.0, 150.0);
    let readout = match f {
        0 => {
            let ti = fx.delay_time.value() as usize;
            if let Some((a, b, beg, end)) = xy_pad(g, "xy0", xx, yy, ww, ww, (ti as f32 + 0.5) / 4.0, fx.delay_fb.value(), col, "Time", "Feedback") {
                let p = &fx.delay_time;
                let ni = ((a * 4.0) as usize).min(3);
                if beg {
                    c.setter.begin_set_parameter(p);
                    c.setter.begin_set_parameter(&fx.delay_fb);
                }
                c.setter.set_parameter(p, [crate::DelayTime::Sixteenth, crate::DelayTime::Eighth, crate::DelayTime::DottedEighth, crate::DelayTime::Quarter][ni]);
                c.setter.set_parameter_normalized(&fx.delay_fb, b);
                if end {
                    c.setter.end_set_parameter(p);
                    c.setter.end_set_parameter(&fx.delay_fb);
                }
            }
            format!("{} · fb {:.0}%", ["1/16", "1/8", "1/8 dot", "1/4"][ti], fx.delay_fb.value() * 100.0)
        }
        1 => {
            if let Some((a, b, beg, end)) = xy_pad(g, "xy1", xx, yy, ww, ww, fx.reverb_size.value(), fx.reverb_damp.value(), col, "Size", "Damping") {
                xy_set(c, &fx.reverb_size, &fx.reverb_damp, a, b, beg, end);
            }
            format!("size {:.0}% · damp {:.0}%", fx.reverb_size.value() * 100.0, fx.reverb_damp.value() * 100.0)
        }
        2 => {
            if let Some((a, b, beg, end)) = xy_pad(g, "xy2", xx, yy, ww, ww, fx.flanger_rate.value(), fx.flanger_depth.value(), col, "Rate", "Depth") {
                xy_set(c, &fx.flanger_rate, &fx.flanger_depth, a, b, beg, end);
            }
            format!("{:.2} Hz · {:.0}%", fx.flanger_hz(), fx.flanger_depth.value() * 100.0)
        }
        3 => {
            if let Some((a, b, beg, end)) = xy_pad(g, "xy3", xx, yy, ww, ww, fx.chorus_rate.value(), fx.chorus_depth.value(), col, "Rate", "Depth") {
                xy_set(c, &fx.chorus_rate, &fx.chorus_depth, a, b, beg, end);
            }
            format!("{:.2} Hz · {:.0}%", fx.chorus_hz(), fx.chorus_depth.value() * 100.0)
        }
        4 => {
            if let Some((a, b, beg, end)) = xy_pad(g, "xy4", xx, yy, ww, ww, fx.filter_cut.value(), fx.filter_res.value(), col, "Cutoff", "Resonance") {
                xy_set(c, &fx.filter_cut, &fx.filter_res, a, b, beg, end);
            }
            format!("{:.0} Hz · res {:.0}%", fx.cutoff_hz(), fx.filter_res.value() * 100.0)
        }
        _ => {
            if let Some((a, b, beg, end)) = xy_pad(g, "xy5", xx, yy, ww, ww, fx.grain_size.value(), fx.grain_spread.value(), col, "Grain size", "Spread") {
                xy_set(c, &fx.grain_size, &fx.grain_spread, a, b, beg, end);
            }
            format!("{:.0} ms · spread {:.0}%", (0.02 + fx.grain_size.value() * 0.25) * 1000.0, fx.grain_spread.value() * 100.0)
        }
    };
    g.text(&readout, 744.0, 630.0, Fnt::Mono, 11.0, T_, L, 0.0);
    let users: Vec<&str> = (0..NUM_TRACKS).filter(|&t| c.params.tracks[t].send(f).value() > 0.0).map(|t| VOICE_NAMES[t]).collect();
    let mut u = if users.is_empty() { "No track sends here yet".to_string() } else { format!("From: {}", users.join(", ")) };
    if u.chars().count() > 40 {
        u = format!("{}…", u.chars().take(39).collect::<String>());
    }
    g.text(&u, 744.0, 650.0, Fnt::Sans, 10.5, M_, L, 0.0);
    let (sx, sw) = (908.0, 110.0);
    let mut y = 474.0;
    let pct = |p: &FloatParam| format!("{:.0}%", p.value() * 100.0);
    match f {
        0 => {
            param_line(g, c, &fx.delay_tone, "dtone", sx, y, sw, "Tone", &pct(&fx.delay_tone), col, "Darker or brighter echoes");
            y += 46.0;
        }
        2 => {
            param_line(g, c, &fx.flanger_fb, "ffb", sx, y, sw, "Feedback", &pct(&fx.flanger_fb), col, "");
            y += 46.0;
        }
        4 => {
            g.cap("Type", sx, y, M_, L, 10.0);
            if pill(g, "ftype", sx, y + 9.0, sw, 22.0, &format!("{} ›", ["Low-pass", "High-pass", "Band-pass"][fx.filter_type.value() as usize]), false, PillOpt { size: 10.5, tip: "Which frequencies pass", ..Default::default() }).clicked() {
                cycle_enum(c, &fx.filter_type);
            }
            y += 46.0;
            g.cap("LFO speed", sx, y, M_, L, 10.0);
            if pill(g, "flrate", sx, y + 9.0, sw, 22.0, &format!("{} ›", ["4 bars", "1 bar", "1/2", "1/4", "1/8"][fx.filter_lrate.value() as usize]), false, PillOpt { size: 10.5, tip: "How fast it sweeps, synced to the tempo", ..Default::default() }).clicked() {
                cycle_enum(c, &fx.filter_lrate);
            }
            y += 46.0;
            param_line(g, c, &fx.filter_depth, "fdepth", sx, y, sw, "LFO depth", &pct(&fx.filter_depth), col, "");
            y += 46.0;
        }
        5 => {
            g.cap("Pitch", sx, y, M_, L, 10.0);
            if pill(g, "gpitch", sx, y + 9.0, sw, 22.0, &format!("{} ›", ["Same", "+1 oct", "−1 oct", "Random"][fx.grain_pitch.value() as usize]), false, PillOpt { size: 10.5, tip: "Grains at the same pitch, an octave up or down, or a mix", ..Default::default() }).clicked() {
                cycle_enum(c, &fx.grain_pitch);
            }
            y += 46.0;
        }
        _ => {}
    }
    let ret = fx.ret(f);
    param_line(g, c, ret, &format!("ret{f}"), sx, y, sw, "Return", &pct(ret), col, "How loud the effect comes back");
}

fn stutter_section(g: &mut Gx, c: &C, v: &mut View) {
    g.line(1030.0, 436.0, 1030.0, 686.0, HAIR, 1.0);
    g.cap("Stutter", 1084.0, 446.0, G_, CT, 10.0);
    let on = c.shared.holds() & HOLD_STUTTER != 0;
    let resp = g.hit("stutter", 1044.0, 472.0, 80.0, 80.0).on_hover_text("Hold: the tracks ticked in Stut repeat the last slice, locked to the beat");
    learnable(g, v, &resp, "stutter", 1044.0, 472.0, 80.0, 80.0);
    if resp.is_pointer_button_down_on() && g.ui.input(|i| i.pointer.primary_down()) {
        v.gui_holds |= HOLD_STUTTER;
    }
    g.circle(1084.0, 512.0, 40.0, Some(if on { alpha(G_, 0.85) } else if resp.hovered() { ga(26) } else { ga(13) }), Some((G_, 1.2)));
    let ink = Color32::from_rgb(0x14, 0x11, 0x0a);
    g.text("HOLD", 1084.0, 508.0, Fnt::Bold, 14.0, if on { ink } else { G_ }, CT, 2.0);
    g.text(if on { "repeating" } else { "to repeat" }, 1084.0, 526.0, Fnt::Sans, 10.0, if on { ink } else { M_ }, CT, 0.0);
    g.cap("Slice", 1046.0, 574.0, M_, L, 10.0);
    let cur = c.shared.stutter_rate.load(Ordering::Relaxed) as usize;
    for (i, name) in ["1/4", "1/8", "1/16", "1/32"].iter().enumerate() {
        let (x, y) = (1046.0 + (i % 2) as f32 * 46.0, 584.0 + (i / 2) as f32 * 28.0);
        let r = pill(g, ("srate", i), x, y, 42.0, 22.0, name, cur == i, PillOpt { size: 10.5, tip: "Repeat this length of slice", ..Default::default() });
        learnable(g, v, &r, &format!("srate{i}"), x, y, 42.0, 22.0);
        if r.clicked() {
            c.shared.stutter_rate.store(i as u8, Ordering::Relaxed);
        }
    }
    let _ = STUTTER_BEATS;
    let n = v.proj.tracks.iter().filter(|t| t.stut).count();
    g.text(&if n > 0 { format!("Grabs {n} track{}", if n > 1 { "s" } else { "" }) } else { "No tracks ticked".into() }, 1046.0, 654.0, Fnt::Sans, 10.5, if n > 0 { M_ } else { RED }, L, 0.0);
    g.text("tick them in Stut", 1046.0, 670.0, Fnt::Sans, 10.5, M_, L, 0.0);
}

// ================= popups =================
fn popup_box(g: &mut Gx, id: &str, x: f32, y: f32, w: f32, h: f32) {
    g.fill_rr(x, y, w, h, 10.0, Color32::from_rgb(10, 13, 36));
    g.stroke_rr(x, y, w, h, 10.0, LINE, 1.0);
    // swallow clicks so nothing underneath reacts
    let _ = g.hit((id, "bg"), x, y, w, h);
}

fn open_project(c: &C, v: &mut View, mut p: Project) {
    let _ = project::save_project(&v.proj);
    c.shared.own_play.store(false, Ordering::Relaxed);
    p.repair();
    v.undo.clear();
    v.page = p.cur / 12;
    for (t, ts) in p.tracks.iter().enumerate() {
        match &ts.sample_path {
            Some(path) => c.shared.samples.start_load(t, path.into(), |_| {}),
            None => c.shared.samples.clear(t),
        }
    }
    c.shared.request.store(p.cur as i32, Ordering::Relaxed);
    c.shared.cur_scene.store(p.cur, Ordering::Relaxed);
    v.saved_snapshot = serde_json::to_string(&p).unwrap_or_default();
    v.proj = p;
    v.proj_open = false;
}

fn unique_name(v: &View, base: &str) -> String {
    let taken = |n: &str| v.projects.iter().any(|(p, _)| p.eq_ignore_ascii_case(n)) || v.proj.name.eq_ignore_ascii_case(n);
    if !taken(base) {
        return base.into();
    }
    (2..200).map(|i| format!("{base} {i}")).find(|n| !taken(n)).unwrap_or_else(|| base.into())
}

fn proj_popup(g: &mut Gx, c: &C, v: &mut View) {
    let (x, y, w, h) = (24.0, 66.0, 300.0, 330.0);
    popup_box(g, "pp", x, y, w, h);
    g.cap("Projects", x + 14.0, y + 18.0, G_, L, 10.0);
    if pill(g, "pp-x", x + w - 32.0, y + 7.0, 24.0, 22.0, "×", false, PillOpt { tip: "Close", ..Default::default() }).clicked() {
        v.proj_open = false;
    }
    if let Some(buf) = v.rename_edit.as_mut() {
        g.cap("New name", x + 14.0, y + 46.0, M_, L, 9.0);
        let r = g.rc(x + 12.0, y + 56.0, w - 24.0, 26.0);
        let font = g.font(Fnt::Sans, 13.0);
        let resp = g.ui.put(r, egui::TextEdit::singleline(buf).font(font).char_limit(40));
        if !resp.has_focus() && !resp.lost_focus() {
            resp.request_focus();
        }
        let (enter, esc) = g.ui.input(|i| (i.key_pressed(egui::Key::Enter), i.key_pressed(egui::Key::Escape)));
        if esc {
            v.rename_edit = None;
        } else if enter || resp.lost_focus() {
            let name = buf.trim().to_string();
            v.rename_edit = None;
            if !name.is_empty() && name != v.proj.name {
                let old = project::library_dir().map(|d| d.join(project::file_name_for(&v.proj.name)));
                v.proj.name = name;
                if project::save_project(&v.proj).is_ok() {
                    if let Some(o) = old {
                        let _ = std::fs::remove_file(o);
                    }
                }
                v.projects = project::list_projects();
            }
        }
        return;
    }
    let list = v.projects.clone();
    let mut open: Option<PathBuf> = None;
    let mut delete: Option<(usize, PathBuf)> = None;
    for (j, (name, path)) in list.iter().take(11).enumerate() {
        let ry = y + 34.0 + j as f32 * 22.0;
        let is_cur = name == &v.proj.name;
        let r = g.hit(("pp", j), x + 8.0, ry, w - 46.0, 20.0).on_hover_text("Open this project");
        if is_cur {
            g.fill_rr(x + 8.0, ry, w - 46.0, 20.0, 10.0, ga(46));
        } else if r.hovered() {
            g.fill_rr(x + 8.0, ry, w - 46.0, 20.0, 10.0, ga(18));
        }
        g.text(&format!("{:02}", j + 1), x + 18.0, ry + 10.5, Fnt::Mono, 10.5, M_, L, 0.0);
        let shown = if name.chars().count() > 28 { format!("{}…", name.chars().take(27).collect::<String>()) } else { name.clone() };
        g.text(&shown, x + 42.0, ry + 10.5, Fnt::Sans, 12.0, if is_cur { G_ } else { T_ }, L, 0.0);
        if r.clicked() && !is_cur {
            open = Some(path.clone());
        }
        if !is_cur && pill(g, ("ppdel", j), x + w - 34.0, ry, 24.0, 20.0, "×", false, PillOpt { col: Some(RED), tip: "Delete this project (click twice)", ..Default::default() }).clicked() {
            delete = Some((j, path.clone()));
        }
    }
    if list.len() > 11 {
        g.text(&format!("…and {} more in Documents › Euclid Eight › Projects", list.len() - 11), x + 14.0, y + h - 54.0, Fnt::Sans, 10.0, M_, L, 0.0);
    }
    if let Some(p) = open {
        match project::load_project(&p) {
            Ok(pr) => open_project(c, v, pr),
            Err(e) => v.flash(format!("Couldn't open it: {e}")),
        }
    }
    if let Some((j, p)) = delete {
        if matches!(v.del_confirm, Some((k, t)) if k == j && t.elapsed() < Duration::from_millis(2500)) {
            let _ = std::fs::remove_file(&p);
            v.projects = project::list_projects();
            v.del_confirm = None;
        } else {
            v.del_confirm = Some((j, Instant::now()));
            v.flash("Click × again to delete it");
        }
    }
    let by = y + h - 36.0;
    let full = list.len() >= 99;
    if pill(g, "ppnew", x + 10.0, by, 78.0, 24.0, "+ New", false, PillOpt { dis: full, tip: "Start an empty project", ..Default::default() }).clicked() {
        let name = unique_name(v, &format!("Project {:02}", list.len() + 1));
        let p = Project::empty(&name);
        let _ = project::save_project(&p);
        open_project(c, v, p);
    }
    if pill(g, "ppdup", x + 94.0, by, 88.0, 24.0, "Duplicate", false, PillOpt { dis: full, tip: "Copy this project under a new name", ..Default::default() }).clicked() {
        let mut p = v.proj.clone();
        p.name = unique_name(v, &format!("{} copy", v.proj.name));
        let _ = project::save_project(&p);
        open_project(c, v, p);
    }
    if pill(g, "ppren", x + 188.0, by, 80.0, 24.0, "Rename", false, PillOpt { tip: "Rename this project", ..Default::default() }).clicked() {
        v.rename_edit = Some(v.proj.name.clone());
    }
}

fn load_popup(g: &mut Gx, _c: &C, v: &mut View) {
    let t = v.sel;
    let (x, y, w, h) = (470.0, 374.0, 240.0, 180.0);
    popup_box(g, "lp", x, y, w, h);
    g.cap(&format!("Load onto {}", VOICE_NAMES[t]), x + 14.0, y + 18.0, G_, L, 10.0);
    if pill(g, "lp-x", x + w - 32.0, y + 7.0, 24.0, 22.0, "×", false, PillOpt { tip: "Close", ..Default::default() }).clicked() {
        v.load_open = false;
    }
    if v.library.is_empty() {
        g.text("Nothing saved yet.", x + 14.0, y + 52.0, Fnt::Sans, 12.5, T_, L, 0.0);
        g.text("Press Save to keep a pattern here.", x + 14.0, y + 72.0, Fnt::Sans, 11.5, M_, L, 0.0);
        return;
    }
    let lib = v.library.clone();
    for (i, (path, sp)) in lib.iter().take(6).enumerate() {
        let ry = y + 34.0 + i as f32 * 22.0;
        let r = g.hit(("lp", i), x + 8.0, ry, w - 46.0, 20.0).on_hover_text("Load this pattern");
        if r.hovered() {
            g.fill_rr(x + 8.0, ry, w - 46.0, 20.0, 10.0, ga(18));
        }
        let name = if sp.name.chars().count() > 28 { format!("{}…", sp.name.chars().take(27).collect::<String>()) } else { sp.name.clone() };
        g.text(&name, x + 18.0, ry + 10.5, Fnt::Sans, 11.5, T_, L, 0.0);
        if r.clicked() {
            v.push_undo();
            let pat = sp.pat.unwrap_or_else(|| {
                let mut tp = TrackPat::new(sp.pulses, sp.steps, sp.rotate);
                if let Some(hits) = &sp.custom {
                    for (k, h) in hits.iter().enumerate().take(32) {
                        tp.hits[k] = *h;
                    }
                    tp.edited = true;
                }
                for (k, vv) in sp.vel.iter().enumerate().take(32) {
                    tp.vel[k] = *vv;
                }
                tp
            });
            *v.tp(t) = pat;
            v.load_open = false;
        }
        if pill(g, ("lpdel", i), x + w - 34.0, ry, 24.0, 20.0, "×", false, PillOpt { col: Some(RED), tip: "Delete from library", ..Default::default() }).clicked() {
            let _ = std::fs::remove_file(path);
            v.library = patterns::library_dir().map(|d| patterns::list(&d)).unwrap_or_default();
        }
    }
}
