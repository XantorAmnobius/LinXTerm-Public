// What can be clicked or typed into on a page, by name and number, for agents.
// Runs in a script world of LinXTerm's own: it shares the page's elements, not its variables, so
// the page neither sees it nor can change what it remembers. It reads and scrolls, and never
// clicks or types: that goes to the page as real input. What a field holds is never told, only
// whether it is filled, and for a password field not even that.
(function () {
    "use strict";
    if (globalThis.linxtermPage) return;
    const MOST = 300, MOST_ELEMENTS = 60000;
    const ROLES = { button: "button", link: "link", checkbox: "checkbox", radio: "radio button", "switch": "switch",
        tab: "tab", menuitem: "menu item", menuitemcheckbox: "menu item", menuitemradio: "menu item", option: "option",
        combobox: "list", listbox: "list", textbox: "text field", searchbox: "text field", slider: "slider",
        spinbutton: "number field", treeitem: "tree item" };
    const INPUTS = { checkbox: "checkbox", radio: "radio button", button: "button", submit: "button", reset: "button",
        image: "button", range: "slider", file: "file chooser", color: "colour chooser", password: "password field", number: "number field" };
    let kept = [], reading = "", readings = 0;

    const tag = el => String(el.localName || "").toLowerCase();
    const style = el => el.ownerDocument.defaultView.getComputedStyle(el);
    const parentOf = el => el.parentElement || el.getRootNode().host || null;
    const words = (text, most) => String(text || "").replace(/\s+/g, " ").trim().slice(0, most);
    function attribute(el, name) { return el.getAttribute ? el.getAttribute(name) || "" : ""; }

    // What an element is for a person, or "" when it is nothing to click or type into.
    function kind(el) {
        const name = tag(el), role = attribute(el, "role").toLowerCase().split(" ")[0];
        if (name === "input") return el.type === "hidden" ? "" : role in ROLES && el.type !== "password" ? ROLES[role] : INPUTS[el.type] || "text field";
        if (role in ROLES) return ROLES[role];
        if (name === "a" || name === "area") return el.hasAttribute("href") ? "link" : "";
        if (name === "button") return "button";
        if (name === "select") return "list";
        if (name === "textarea") return "text field";
        if (name === "summary") return "expander";
        if (el.isContentEditable && !(parentOf(el) && parentOf(el).isContentEditable)) return "text field";
        return "";
    }
    // Elements that only their script or their hand-shaped pointer tells apart from text.
    function loose(el) {
        if (el.hasAttribute("onclick") || (el.hasAttribute("tabindex") && el.tabIndex >= 0)) return "clickable";
        if (style(el).cursor !== "pointer") return "";
        const above = parentOf(el);
        return above && style(above).cursor === "pointer" ? "" : "clickable";
    }
    function field(el) { const k = kind(el); return k === "text field" || k === "number field" || k === "password field" || tag(el) === "select"; }
    function name(el) {
        const byId = attribute(el, "aria-labelledby").split(/\s+/).filter(Boolean)
            .map(id => { const at = el.getRootNode().getElementById ? el.getRootNode().getElementById(id) : null; return at && !field(at) ? at.innerText || at.textContent : ""; }).join(" ");
        const labels = el.labels ? Array.from(el.labels).map(l => Array.from(l.childNodes).filter(n => n !== el && !(n.contains && n.contains(el) && field(el)))
            .map(n => n.nodeType === 3 ? n.data : n.innerText || "").join(" ")).join(" ") : "";
        const inside = field(el) ? "" : tag(el) === "input" ? (["button", "submit", "reset"].includes(el.type) ? el.value || (el.type === "button" ? "" : el.type) : "") : el.innerText || "";
        const picture = el.querySelector ? el.querySelector("img[alt],svg title,[aria-label]") : null;
        const choices = [byId, attribute(el, "aria-label"), labels, inside, attribute(el, "alt"), attribute(el, "title"), attribute(el, "placeholder"),
            picture ? attribute(picture, "alt") || attribute(picture, "aria-label") || picture.textContent : "", attribute(el, "name")];
        for (const choice of choices) { const text = words(choice, 100); if (text) return text; }
        if (tag(el) === "a") return words(attribute(el, "href").split(/[?#]/)[0].split("/").filter(Boolean).pop() || "", 60);
        return "";
    }
    const disabled = el => el.matches(":disabled") || attribute(el, "aria-disabled") === "true" || !!el.closest("[inert]");
    function state(el) {
        const told = [], aria = key => attribute(el, "aria-" + key);
        if (disabled(el)) told.push("disabled");
        if (el.readOnly === true) told.push("read only");
        const type = tag(el) === "input" ? el.type : "";
        if (type === "checkbox" || type === "radio") told.push(el.checked ? "checked" : "not checked");
        else if (aria("checked")) told.push(aria("checked") === "true" ? "checked" : "not checked");
        if (aria("selected") === "true" || aria("current") && aria("current") !== "false") told.push("selected");
        if (aria("pressed") === "true") told.push("pressed");
        if (tag(el) === "summary" && el.parentElement) told.push(el.parentElement.open ? "expanded" : "collapsed");
        else if (aria("expanded")) told.push(aria("expanded") === "true" ? "expanded" : "collapsed");
        if (tag(el) === "select") { const chosen = el.selectedOptions && el.selectedOptions[0]; if (chosen) told.push("chosen: " + words(chosen.text, 60)); }
        else if (field(el) && kind(el) !== "password field") told.push((el.isContentEditable ? el.textContent : el.value) ? "filled" : "empty");
        let active = document.activeElement;
        while (active && active !== el && (active.shadowRoot || tag(active) === "iframe")) {
            let next = null;
            try { next = (active.shadowRoot || active.contentDocument).activeElement; } catch (_) { next = null; }
            active = next;
        }
        if (active === el) told.push("focused");
        return told;
    }

    // Where an element's frame is in the window, and the part of the window it shows in.
    function frameBox(frames) {
        let x = 0, y = 0, left = 0, top = 0, right = innerWidth, bottom = innerHeight;
        for (const frame of frames) {
            const r = frame.getBoundingClientRect();
            x += r.left + frame.clientLeft; y += r.top + frame.clientTop;
            left = Math.max(left, x); top = Math.max(top, y);
            right = Math.min(right, x + frame.clientWidth); bottom = Math.min(bottom, y + frame.clientHeight);
        }
        return { x, y, left, top, right, bottom };
    }
    // A hidden checkbox or file field is clicked through its label, as a person does.
    function target(el) {
        const r = el.getBoundingClientRect();
        const shown = r.width >= 2 && r.height >= 2 && (!el.checkVisibility || el.checkVisibility({ visibilityProperty: true, opacityProperty: true }));
        if (shown) return el;
        for (const label of el.labels || []) { const l = label.getBoundingClientRect(); if (l.width >= 2 && l.height >= 2) return label; }
        const visible = r.width >= 2 && r.height >= 2 && (!el.checkVisibility || el.checkVisibility({ visibilityProperty: true }));
        return visible ? el : null;
    }
    // The parts of an element on show, in the window's coordinates. A link broken over lines has several.
    function boxes(item) {
        const el = target(item.el);
        if (!el) return { whole: null, shown: [] };
        const f = frameBox(item.frames), r = el.getBoundingClientRect();
        const whole = { x: f.x + r.left, y: f.y + r.top, width: r.width, height: r.height };
        const shown = Array.from(el.getClientRects()).map(c => {
            const left = Math.max(f.left, f.x + c.left), top = Math.max(f.top, f.y + c.top);
            return { x: left, y: top, width: Math.min(f.right, f.x + c.right) - left, height: Math.min(f.bottom, f.y + c.bottom) - top };
        }).filter(c => c.width >= 2 && c.height >= 2).sort((a, b) => b.width * b.height - a.width * a.height);
        return { whole, shown };
    }
    // The element a click at a point of the window would reach, and the frames on the way to it.
    function under(x, y) {
        const frames = [];
        let root = document, el = null;
        for (let deep = 0; deep < 30; deep++) {
            const next = root.elementFromPoint(x, y);
            if (!next || next === el) break;
            el = next;
            if (el.shadowRoot) { root = el.shadowRoot; continue; }
            if (tag(el) !== "iframe" && tag(el) !== "frame") break;
            let inner = null;
            try { inner = el.contentDocument; } catch (_) { inner = null; }
            if (!inner) return { el, frames, foreign: true };
            const r = el.getBoundingClientRect();
            x -= r.left + el.clientLeft; y -= r.top + el.clientTop;
            frames.push(el); root = inner;
        }
        return { el, frames, foreign: false };
    }
    function reaches(item, x, y) {
        let at = under(x, y).el;
        for (; at; at = parentOf(at)) {
            if (at === item.el) return true;
            if (tag(at) === "label" && at.control === item.el) return true;
            // Another control inside this one, such as a button on a card: a click here is for that.
            if (kind(at)) return false;
        }
        return false;
    }
    function point(item) {
        for (const box of boxes(item).shown.slice(0, 3))
            for (const [across, down] of [[.5, .5], [.25, .5], [.75, .5], [.5, .25], [.5, .75], [.1, .5], [.9, .5], [.5, .1], [.5, .9]]) {
                const x = box.x + box.width * across, y = box.y + box.height * down;
                if (reaches(item, x, y)) return { x, y };
            }
        return null;
    }

    function gather() {
        const found = [];
        let looked = 0, clipped = false, foreign = 0;
        (function walk(root, frames, within) {
            for (const el of root.children || []) {
                if (++looked > MOST_ELEMENTS) { clipped = true; return; }
                let inside = within;
                if (tag(el) === "iframe" || tag(el) === "frame") {
                    let inner = null;
                    try { inner = el.contentDocument; } catch (_) { inner = null; }
                    if (inner) walk(inner, frames.concat([el]), null);
                    else { const r = el.getBoundingClientRect(); if (r.width > 20 && r.height > 20) foreign++; }
                    continue;
                }
                const sure = kind(el), what = sure || (within ? "" : loose(el));
                if (what) {
                    const item = { el, frames, kind: what };
                    if (within && sure) within.holds = true;
                    if (target(el)) { found.push(item); inside = item; }
                }
                if (el.shadowRoot) walk(el.shadowRoot, frames, inside);
                walk(el, frames, inside);
            }
        })(document, [], null);
        // A large part of the page that only takes the keyboard or a hand-shaped pointer, and holds
        // real controls, is not one itself. A small one is: a card with a button on it.
        const large = item => { const r = item.el.getBoundingClientRect(); return r.width * r.height > innerWidth * innerHeight / 4; };
        return { found: found.filter(item => !(item.kind === "clickable" && item.holds && large(item))), clipped, foreign };
    }
    const scale = width => width > 0 && innerWidth > 0 ? width / innerWidth : 1;

    globalThis.linxtermPage = {
        // `width` is the page's width in the window's pixels: they differ when the page is zoomed.
        read(width) {
            const k = scale(width), all = gather(), here = [], elsewhere = [];
            for (const item of all.found) {
                const { whole, shown } = boxes(item);
                if (!whole) continue;
                const told = state(item.el), seen = shown.length > 0 && !!point(item);
                if (!shown.length) told.push("outside the part showing"); else if (!seen) told.push("covered by something else");
                const box = seen ? shown[0] : whole;
                (seen ? here : elsewhere).push({ item, told: { kind: item.kind, name: name(item.el), state: told, seen,
                    x: box.x * k, y: box.y * k, width: box.width * k, height: box.height * k } });
            }
            const listed = here.concat(elsewhere);
            kept = listed.slice(0, MOST).map(entry => entry.item);
            reading = "read-" + (++readings);
            return { reading, controls: listed.slice(0, MOST).map(entry => entry.told), clipped: all.clipped || listed.length > MOST, other_sites: all.foreign };
        },
        // Where to click a numbered control now. One that is out of sight is scrolled to first.
        aim(id, n, width) {
            const item = id === reading ? kept[n - 1] : null;
            if (!item) return { error: "The controls were read again since then. Use the newest frame_id." };
            if (!item.el.isConnected || item.frames.some(f => !f.isConnected)) return { error: "That control is no longer on the page. Read the controls again." };
            const what = { kind: item.kind, name: name(item.el) };
            if (disabled(item.el)) return Object.assign(what, { error: "That control is disabled." });
            let at = point(item), scrolled = false;
            if (!at) {
                const el = target(item.el);
                if (!el) return Object.assign(what, { error: "That control is hidden now. Read the controls again." });
                el.scrollIntoView({ block: "center", inline: "center", behavior: "instant" });
                scrolled = true; at = point(item);
            }
            if (!at) {
                const box = boxes(item).shown[0], over = box ? describe(under(box.x + box.width / 2, box.y + box.height / 2)) : null;
                return Object.assign(what, { error: "That control is covered" + (over && over.kind ? " by: " + words(over.kind + " " + over.name, 80) : "") + ". Close or move what covers it first." });
            }
            const k = scale(width);
            return Object.assign(what, { x: at.x * k, y: at.y * k, scrolled });
        },
        // Asked before text goes in: "password" when it would land in a password field, which is a person's to
        // fill in; "frame" when the focus is in a part from another site, where that cannot be seen; or "". For
        // `ms` after, what reaches a password field the page moves the focus to is dropped.
        typing(ms) {
            let e = document.activeElement;
            for (;;) {
                const inside = e && (e.contentDocument ? e.contentDocument.activeElement : e.shadowRoot ? e.shadowRoot.activeElement : null);
                if (!inside) break;
                e = inside;
            }
            if (e && (tag(e) === "iframe" || tag(e) === "frame")) return "frame";
            if (e && tag(e) === "input" && e.type === "password") return "password";
            const stop = event => { const at = event.composedPath()[0]; if (at && at.type === "password") event.preventDefault(); };
            for (const where of new Set([document, (e && e.ownerDocument) || document])) {
                where.addEventListener("beforeinput", stop, true);
                setTimeout(() => where.removeEventListener("beforeinput", stop, true), ms);
            }
            return "";
        },
        // What is at a point of the page's item, for telling an agent what its click hit.
        at(x, y, width) { const k = scale(width); return describe(under(x / k, y / k)); }
    };
    function describe(found) {
        if (found.foreign) return { kind: "a part from another site", name: "" };
        if (!found.el) return { kind: "", name: "" };
        for (let at = found.el; at; at = parentOf(at)) {
            const control = tag(at) === "label" && at.control ? at.control : at, what = kind(control) || loose(control);
            if (what) return { kind: what, name: name(control), state: disabled(control) ? ["disabled"] : [] };
        }
        return { kind: "nothing to click", name: found.el === found.el.ownerDocument.body || tag(found.el) === "html" ? "" : words(found.el.innerText, 60) };
    }
})();
