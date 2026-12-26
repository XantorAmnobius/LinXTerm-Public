//! The HTML page of a report: one file, nothing fetched, readable without LinXTerm.
//!
//! Each system has cards with each measurement's average, lowest and highest, coloured by the
//! report's bands, and a chart for each measurement that fits the window as it is resized: a
//! scale with grid lines, the report's levels (its bands' warning and critical values, and its
//! alerts' thresholds) as labelled lines, the polls that had a problem marked, and each poll's
//! time and value shown under the pointer. The tables hold every value for printing and for pages
//! shown without scripts. Names and problems from the systems are escaped, and the charts' data
//! is JSON in which no `<` can end its script.
use super::{
    escape, followed, summary, summary_of, time, Metric, Poll, ProcessWhen, Report, Results,
    PROCESS_VALUES,
};
use serde_json::{json, Value};

/// A horizontal line drawn across a chart.
fn level(value: f64, label: String, kind: &str, colour: &str) -> Value {
    json!({"value":value,"label":label,"kind":kind,"colour":colour})
}

fn unit(metric: Metric) -> &'static str {
    match metric {
        Metric::Cpu | Metric::Memory | Metric::Disk => "%",
        Metric::Load => "",
        Metric::Uptime => "h",
    }
}

fn minutes(seconds: u32) -> String {
    match seconds {
        0 => String::new(),
        s if s % 3600 == 0 => format!(" for {} h", s / 3600),
        s if s % 60 == 0 => format!(" for {} min", s / 60),
        s => format!(" for {s} s"),
    }
}

/// The report's levels for a measurement: its band's warning and critical values, and its alerts.
fn metric_levels(report: &Report, metric: Metric) -> Vec<Value> {
    let mut levels = Vec::new();
    for band in report.bands.iter().filter(|b| b.metric == metric) {
        levels.push(level(
            band.warn,
            format!("Warning {}", trim(band.warn)),
            "warn",
            &band.colours[1],
        ));
        levels.push(level(
            band.critical,
            format!("Critical {}", trim(band.critical)),
            "critical",
            &band.colours[2],
        ));
    }
    for threshold in report.thresholds.iter().filter(|t| t.metric == metric) {
        levels.push(level(
            threshold.above,
            format!(
                "Alert above {}{}",
                trim(threshold.above),
                minutes(threshold.for_seconds)
            ),
            "alert",
            "#d6453d",
        ));
    }
    levels
}

/// The alerts on a process's processor use or memory, as levels of its charts.
fn process_levels(report: &Report, name: &str, what: &str) -> Vec<Value> {
    report
        .process_alerts
        .iter()
        .filter(|a| a.name == name)
        .filter(|a| {
            matches!(
                (a.when, what),
                (ProcessWhen::ProcessorAbove, "processor %")
                    | (ProcessWhen::MemoryAbove, "memory MiB")
            )
        })
        .map(|a| {
            level(
                a.above,
                format!("Alert above {}{}", trim(a.above), minutes(a.for_seconds)),
                "alert",
                "#d6453d",
            )
        })
        .collect()
}

/// A number as short as it can be written: 90, 2.5.
fn trim(value: f64) -> String {
    let text = format!("{value:.2}");
    text.trim_end_matches('0').trim_end_matches('.').to_string()
}

/// The colour a band gives a value, if the report has a band for the measurement.
fn band_colour(report: &Report, metric: Metric, value: f64) -> Option<&str> {
    report.bands.iter().find(|b| b.metric == metric).map(|b| {
        if value >= b.critical {
            b.colours[2].as_str()
        } else if value >= b.warn {
            b.colours[1].as_str()
        } else {
            b.colours[0].as_str()
        }
    })
}

/// JSON for a script element: nothing in it can close the element.
fn script_json(value: &Value) -> String {
    value
        .to_string()
        .replace('<', "\\u003c")
        .replace('>', "\\u003e")
        .replace('&', "\\u0026")
}

/// A chart of points over time, for the page's script to draw at the width it is given.
fn chart(
    title: &str,
    unit: &str,
    percent: bool,
    points: &[(u64, f64)],
    levels: Vec<Value>,
    problems: &[(u64, String)],
) -> String {
    if points.is_empty() {
        return String::new();
    }
    let data = json!({"title":title,"unit":unit,"percent":percent,
        "points":points.iter().map(|(at,v)|json!([at,v])).collect::<Vec<_>>(),
        "levels":levels,
        "problems":problems.iter().map(|(at,text)|json!([at,text])).collect::<Vec<_>>()});
    let low = points.iter().map(|p| p.1).fold(f64::INFINITY, f64::min);
    let high = points.iter().map(|p| p.1).fold(f64::NEG_INFINITY, f64::max);
    format!(
        "<figure class=\"chart\"><figcaption><span class=\"title\">{}</span><span class=\"range\">{} to {}{}</span></figcaption><div class=\"plot\" role=\"img\" aria-label=\"{} over time, from {} to {}\"></div><noscript>The chart needs scripts to draw; the table below holds the values.</noscript><script type=\"application/json\">{}</script></figure>",
        escape(title),
        trim(low),
        trim(high),
        escape(unit),
        escape(title),
        trim(low),
        trim(high),
        script_json(&data)
    )
}

impl Results<'_> {
    /// The page for one run.
    pub fn html(&self) -> String {
        let systems = self.systems.len();
        let mut meta = format!(
            "{} to {} UTC · {} {}",
            time(self.from).replace('T', " ").replace('Z', ""),
            time(self.to).replace('T', " ").replace('Z', ""),
            systems,
            if systems == 1 { "system" } else { "systems" }
        );
        if self.report.interval > 0 {
            meta += &format!(" · polled every {}", every(self.report.interval));
        }
        if self.rounds > 0 {
            meta += &format!(
                " · {} {}",
                self.rounds,
                if self.rounds == 1 { "round" } else { "rounds" }
            );
        }
        format!(
            "{}<header class=\"top\"><div class=\"eyebrow\">LinXTerm report</div><h1>{}</h1><p class=\"meta\">{}</p></header><main>{}</main>{}",
            head(&self.report.name),
            escape(&self.report.name),
            escape(&meta),
            self.html_sections("h2"),
            foot()
        )
    }

    /// Each system: its cards, charts, table and problems, under headings of the level given.
    pub(super) fn html_sections(&self, heading: &str) -> String {
        let mut out = String::new();
        for (name, polls) in &self.systems {
            let problems: Vec<(u64, String)> = polls
                .iter()
                .filter_map(|p| p.problem.clone().map(|text| (p.at, text)))
                .collect();
            out += &format!(
                "<section class=\"system\"><{heading}>{}</{heading}><p class=\"meta\">{} {}{}</p>",
                escape(name),
                polls.len(),
                if polls.len() == 1 { "poll" } else { "polls" },
                if problems.is_empty() {
                    String::new()
                } else {
                    format!(
                        " · <span class=\"bad\">{} with a problem</span>",
                        problems.len()
                    )
                }
            );
            out += &self.cards(polls);
            out += "<div class=\"charts\">";
            for metric in &self.report.metrics {
                let points: Vec<(u64, f64)> = polls
                    .iter()
                    .filter_map(|p| p.values.get(metric).map(|v| (p.at, *v)))
                    .collect();
                out += &chart(
                    metric.label(),
                    unit(*metric),
                    matches!(metric, Metric::Cpu | Metric::Memory | Metric::Disk),
                    &points,
                    metric_levels(self.report, *metric),
                    &problems,
                );
            }
            for process in &self.report.processes {
                for (what, read) in PROCESS_VALUES.iter().skip(1) {
                    let points: Vec<(u64, f64)> = polls
                        .iter()
                        .filter_map(|p| followed(p, process).and_then(read).map(|v| (p.at, v)))
                        .collect();
                    out += &chart(
                        &format!("{process}: {what}"),
                        if *what == "processor %" { "%" } else { " MiB" },
                        *what == "processor %",
                        &points,
                        process_levels(self.report, process, what),
                        &problems,
                    );
                }
            }
            out += "</div>";
            out += &self.table(polls);
            if !problems.is_empty() {
                out += "<ul class=\"problems\">";
                for (at, text) in &problems {
                    out += &format!(
                        "<li><time>{}</time> {}</li>",
                        time(*at).replace('T', " ").replace('Z', " UTC"),
                        escape(text)
                    );
                }
                out += "</ul>";
            }
            out += "</section>";
        }
        out
    }

    /// A card for each measurement: its average, coloured by the report's band, and its range.
    fn cards(&self, polls: &[Poll]) -> String {
        let mut out = String::from("<div class=\"cards\">");
        for metric in &self.report.metrics {
            let Some(s) = summary(polls, *metric) else {
                out += &format!(
                    "<div class=\"card empty\"><div class=\"label\">{}</div><div class=\"value\">–</div><div class=\"sub\">no values</div></div>",
                    metric.label()
                );
                continue;
            };
            let colour = band_colour(self.report, *metric, s.average)
                .map(|c| format!(" style=\"--accent:{c}\""))
                .unwrap_or_default();
            let above = self
                .report
                .thresholds
                .iter()
                .filter(|t| t.metric == *metric)
                .map(|t| {
                    polls
                        .iter()
                        .filter(|p| p.values.get(metric).is_some_and(|v| *v > t.above))
                        .count()
                })
                .max()
                .unwrap_or(0);
            let alert = if above > 0 {
                format!(
                    "<div class=\"badge\">Above the alert level in {above} {}</div>",
                    if above == 1 { "poll" } else { "polls" }
                )
            } else {
                String::new()
            };
            out += &format!(
                "<div class=\"card\"{colour}><div class=\"label\">{}</div><div class=\"value\">{:.1}<small>{}</small></div><div class=\"sub\">average · {:.1} to {:.1} · {} polls</div>{alert}</div>",
                metric.label(),
                s.average,
                escape(unit(*metric)),
                s.low,
                s.high,
                s.polls
            );
        }
        out + "</div>"
    }

    /// Every measurement's lowest, average and highest, for printing and without scripts.
    fn table(&self, polls: &[Poll]) -> String {
        let mut out = String::from("<table><thead><tr><th>Measurement</th><th>Lowest</th><th>Average</th><th>Highest</th><th>Polls</th></tr></thead><tbody>");
        for m in &self.report.metrics {
            out += &match summary(polls, *m) {
                None => format!(
                    "<tr><td>{}</td><td colspan=\"4\">no values</td></tr>",
                    m.label()
                ),
                Some(s) => format!(
                    "<tr><td>{}</td><td>{:.1}</td><td>{:.1}</td><td>{:.1}</td><td>{}</td></tr>",
                    m.label(),
                    s.low,
                    s.average,
                    s.high,
                    s.polls
                ),
            };
        }
        for name in &self.report.processes {
            for (what, read) in PROCESS_VALUES {
                let values: Vec<f64> = polls
                    .iter()
                    .filter_map(|p| followed(p, name).and_then(read))
                    .collect();
                let label = escape(&format!("{name}: {what}"));
                out += &match summary_of(&values) {
                    None => format!("<tr><td>{label}</td><td colspan=\"4\">no values</td></tr>"),
                    Some(s) => format!(
                        "<tr><td>{label}</td><td>{:.1}</td><td>{:.1}</td><td>{:.1}</td><td>{}</td></tr>",
                        s.low, s.average, s.high, s.polls
                    ),
                };
            }
        }
        out + "</tbody></table>"
    }
}

fn every(seconds: u32) -> String {
    match seconds {
        s if s % 3600 == 0 => format!("{} h", s / 3600),
        s if s % 60 == 0 => format!("{} min", s / 60),
        s => format!("{s} s"),
    }
}

/// Several runs on one page: side by side first, then each run as its own page shows it.
pub fn html_many(runs: &[Results]) -> String {
    let mut out = head("Reports compared")
        + "<header class=\"top\"><div class=\"eyebrow\">LinXTerm reports</div><h1>Reports compared</h1><p class=\"meta\">";
    out += &format!(
        "{} runs side by side: each measurement's average, with its lowest and highest.</p></header><main><section class=\"system\"><div class=\"scroll\"><table class=\"compare\"><thead><tr><th>System</th><th>Measurement</th>",
        runs.len()
    );
    for run in runs {
        out += &format!(
            "<th>{}<br><span class=\"when\">{} to {}</span></th>",
            escape(&run.report.name),
            time(run.from),
            time(run.to)
        );
    }
    out += "</tr></thead><tbody>";
    for row in super::compare(runs) {
        out += &format!(
            "<tr><td>{}</td><td>{}</td>",
            escape(&row.system),
            escape(&row.label)
        );
        for cell in &row.runs {
            match cell {
                Some(s) => {
                    out += &format!("<td>{:.1} ({:.1} to {:.1})</td>", s.average, s.low, s.high)
                }
                None => out += "<td></td>",
            }
        }
        out += "</tr>";
    }
    out += "</tbody></table></div></section>";
    for run in runs {
        out += &format!(
            "<section class=\"run\"><h2>{}</h2><p class=\"meta\">{} to {} UTC</p>{}</section>",
            escape(&run.report.name),
            time(run.from),
            time(run.to),
            run.html_sections("h3")
        );
    }
    out + "</main>" + &foot()
}

fn head(title: &str) -> String {
    format!(
        "<!doctype html><html lang=\"en\"><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width,initial-scale=1\"><meta name=\"generator\" content=\"LinXTerm\"><title>{}</title><style>{STYLE}</style></head><body>",
        escape(title)
    )
}

fn foot() -> String {
    format!("<footer>Made by LinXTerm. Times are UTC. Move the pointer over a chart to read each poll.</footer><script>{SCRIPT}</script></body></html>\n")
}

const STYLE: &str = r#":root{--bg:#f4f6f9;--panel:#fff;--ink:#1d2430;--muted:#5d6878;--line:#e3e7ee;--grid:#e9edf3;--accent:#2f7de1;--series:#2f7de1;--bad:#c8433b;color-scheme:light dark}
@media (prefers-color-scheme:dark){:root{--bg:#14171c;--panel:#1d2128;--ink:#e6e9ef;--muted:#9aa4b2;--line:#2d333d;--grid:#2a3039;--series:#5aa2ff;--bad:#ff7a70}}
*{box-sizing:border-box}body{margin:0;background:var(--bg);color:var(--ink);font:14px/1.45 system-ui,-apple-system,"Segoe UI",Roboto,Ubuntu,sans-serif}
header.top{padding:28px clamp(16px,4vw,48px) 20px;background:linear-gradient(135deg,#1f3b63,#2f7de1);color:#fff}
header.top h1{margin:2px 0 4px;font-size:clamp(22px,3vw,30px);font-weight:650}.eyebrow{text-transform:uppercase;letter-spacing:.08em;font-size:11px;opacity:.8}
header.top .meta{margin:0;color:#e8f0ff}main{padding:20px clamp(12px,4vw,48px) 40px;display:grid;gap:22px}
section.system,section.run{background:var(--panel);border:1px solid var(--line);border-radius:12px;padding:18px clamp(12px,2vw,22px);box-shadow:0 1px 2px rgba(0,0,0,.04)}
section.run{background:transparent;border:0;padding:0;box-shadow:none;display:grid;gap:16px}section.run>h2{margin:8px 0 0}
h2,h3{margin:0 0 2px;font-size:18px}.meta{color:var(--muted);margin:0 0 14px}.bad{color:var(--bad)}
.cards{display:grid;grid-template-columns:repeat(auto-fill,minmax(170px,1fr));gap:12px;margin-bottom:18px}
.card{border:1px solid var(--line);border-left:4px solid var(--accent);border-radius:10px;padding:10px 12px;background:var(--panel)}
.card .label{color:var(--muted);font-size:12px}.card .value{font-size:26px;font-weight:650;line-height:1.2}.card .value small{font-size:14px;font-weight:500;color:var(--muted);margin-left:2px}
.card .sub{color:var(--muted);font-size:12px}.card.empty{border-left-color:var(--line)}.badge{margin-top:6px;display:inline-block;font-size:11px;padding:2px 8px;border-radius:999px;background:color-mix(in srgb,var(--bad) 15%,transparent);color:var(--bad)}
.charts{display:grid;grid-template-columns:repeat(auto-fit,minmax(min(100%,520px),1fr));gap:14px;margin-bottom:16px}
figure.chart{margin:0;border:1px solid var(--line);border-radius:10px;padding:10px 12px 6px;position:relative;min-width:0}
figcaption{display:flex;justify-content:space-between;gap:10px;font-weight:600}figcaption .range{color:var(--muted);font-weight:400;font-size:12px}
.plot{position:relative;height:230px}.plot svg{display:block;width:100%;height:100%;overflow:visible}
.plot text{fill:var(--muted);font-size:11px}.plot .grid{stroke:var(--grid);stroke-width:1}.plot .axis{stroke:var(--line)}
.plot .series{fill:none;stroke:var(--series);stroke-width:2;stroke-linejoin:round;stroke-linecap:round}.plot .area{fill:var(--series);opacity:.12}
.plot .level{stroke-width:1.5;stroke-dasharray:6 4}.plot .level-label{font-size:10.5px;font-weight:600}.plot .zone{opacity:.07}
.plot .cross{stroke:var(--muted);stroke-dasharray:3 3}.plot .dot{fill:var(--series);stroke:var(--panel);stroke-width:2}.plot .problem{fill:var(--bad)}
.tip{position:absolute;pointer-events:none;background:var(--panel);color:var(--ink);border:1px solid var(--line);border-radius:8px;padding:6px 9px;font-size:12px;box-shadow:0 4px 14px rgba(0,0,0,.18);white-space:nowrap;transform:translate(-50%,calc(-100% - 12px));display:none;z-index:2}
.tip b{font-size:14px}.tip .t{color:var(--muted)}.tip .p{color:var(--bad);white-space:normal;max-width:260px}
table{border-collapse:collapse;width:100%;font-variant-numeric:tabular-nums}th,td{padding:6px 10px;border-bottom:1px solid var(--line);text-align:right}
th{color:var(--muted);font-weight:600;font-size:12px}th:first-child,td:first-child{text-align:left}tbody tr:hover{background:color-mix(in srgb,var(--series) 6%,transparent)}
.compare th:nth-child(2),.compare td:nth-child(2){text-align:left}.when{font-weight:400;color:var(--muted);font-size:11px}.scroll{overflow-x:auto}
ul.problems{margin:12px 0 0;padding:0;list-style:none}ul.problems li{padding:6px 10px;border-left:3px solid var(--bad);background:color-mix(in srgb,var(--bad) 7%,transparent);margin-bottom:4px;border-radius:4px}
ul.problems time{color:var(--muted);margin-right:8px;font-variant-numeric:tabular-nums}
footer{color:var(--muted);text-align:center;padding:0 16px 28px;font-size:12px}noscript{color:var(--muted)}
@media print{body{background:#fff}header.top{background:none;color:#000;padding:0 0 10px}section.system{break-inside:avoid;box-shadow:none}.tip{display:none!important}}"#;

/// Draws each chart at the width it has, again when the window changes, with grid lines, the
/// report's levels and each poll's value under the pointer. Text is set as text, never as markup.
const SCRIPT: &str = r#"(()=>{const NS="http://www.w3.org/2000/svg";
const el=(n,a,p)=>{const e=document.createElementNS(NS,n);for(const k in a)e.setAttribute(k,a[k]);if(p)p.appendChild(e);return e};
const nice=(lo,hi,n)=>{const span=hi-lo||1,raw=span/n,mag=Math.pow(10,Math.floor(Math.log10(raw))),f=raw/mag,step=(f<=1?1:f<=2?2:f<=2.5?2.5:f<=5?5:10)*mag;return{lo:Math.floor(lo/step)*step,hi:Math.ceil(hi/step)*step,step}};
const pad=n=>String(n).padStart(2,"0");
const day=d=>d.getUTCFullYear()+"-"+pad(d.getUTCMonth()+1)+"-"+pad(d.getUTCDate());
const clock=d=>pad(d.getUTCHours())+":"+pad(d.getUTCMinutes());
const fmt=v=>Math.abs(v)>=100?v.toFixed(0):Math.abs(v)>=10?v.toFixed(1):v.toFixed(2);
const STEPS=[60,300,600,900,1800,3600,7200,10800,21600,43200,86400,172800,604800];
function draw(fig){const data=JSON.parse(fig.querySelector('script[type="application/json"]').textContent);
const box=fig.querySelector(".plot");box.textContent="";const W=Math.max(240,box.clientWidth),H=box.clientHeight||230;
const L=46,R=12,T=12,B=26,w=W-L-R,h=H-T-B;const pts=data.points,unit=data.unit||"";
let lo=Math.min(...pts.map(p=>p[1])),hi=Math.max(...pts.map(p=>p[1]));
for(const l of data.levels){lo=Math.min(lo,l.value);hi=Math.max(hi,l.value)}
if(data.percent){lo=Math.min(0,lo);hi=Math.max(100,hi)}if(hi===lo){hi+=1;lo-=1}
const y=nice(lo,hi,5);const t0=pts[0][0],t1=Math.max(pts[pts.length-1][0],t0+1);
const X=t=>L+(t-t0)/(t1-t0)*w,Y=v=>T+h-(v-y.lo)/(y.hi-y.lo)*h;
const svg=el("svg",{viewBox:`0 0 ${W} ${H}`,preserveAspectRatio:"none"},box);
const places=Math.max(0,Math.min(3,-Math.floor(Math.log10(y.step)+1e-9)+(y.step/Math.pow(10,Math.floor(Math.log10(y.step)))===2.5?1:0)));
for(let v=y.lo;v<=y.hi+y.step/2;v+=y.step){el("line",{class:"grid",x1:L,x2:L+w,y1:Y(v),y2:Y(v)},svg);el("text",{x:L-6,y:Y(v)+4,"text-anchor":"end"},svg).textContent=v.toFixed(places)+unit.trim()}
const span=t1-t0,want=Math.max(2,Math.floor(w/90));let step=STEPS.find(s=>span/s<=want)||STEPS[STEPS.length-1];
let lastDay="";for(let t=Math.ceil(t0/step)*step;t<=t1;t+=step){const d=new Date(t*1000),x=X(t);el("line",{class:"grid",x1:x,x2:x,y1:T,y2:T+h},svg);const dd=day(d),label=step>=86400||dd!==lastDay&&lastDay?dd.slice(5)+(step<86400?" "+clock(d):""):clock(d);lastDay=dd;el("text",{x,y:T+h+17,"text-anchor":"middle"},svg).textContent=label}
el("line",{class:"axis",x1:L,x2:L+w,y1:T+h,y2:T+h},svg);
const levels=data.levels.slice().sort((a,b)=>a.value-b.value);
for(const l of levels){if(l.kind==="warn"||l.kind==="critical"){el("rect",{class:"zone",x:L,width:w,y:T,height:Math.max(0,Y(l.value)-T),fill:l.colour},svg)}}
levels.forEach((l,i)=>{const yy=Y(l.value);el("line",{class:"level",x1:L,x2:L+w,y1:yy,y2:yy,stroke:l.colour},svg);const tx=el("text",{class:"level-label",x:L+w-4,y:yy-4,"text-anchor":"end",fill:l.colour},svg);tx.textContent=l.label});
const gaps=pts.slice(1).map((p,i)=>p[0]-pts[i][0]).sort((a,b)=>a-b),usual=gaps.length?gaps[Math.floor(gaps.length/2)]:0;
const runs=[];let run=[];pts.forEach((p,i)=>{if(i&&usual&&p[0]-pts[i-1][0]>usual*1.5){runs.push(run);run=[]}run.push(p)});runs.push(run);
for(const r of runs){const line=r.map((p,i)=>(i?"L":"M")+X(p[0]).toFixed(1)+","+Y(p[1]).toFixed(1)).join("");
if(r.length>1){el("path",{class:"area",d:line+`L${X(r[r.length-1][0]).toFixed(1)},${T+h}L${X(r[0][0]).toFixed(1)},${T+h}Z`},svg);el("path",{class:"series",d:line},svg)}
else el("circle",{class:"dot",cx:X(r[0][0]),cy:Y(r[0][1]),r:3},svg)}
for(const [t,text] of data.problems){if(t<t0||t>t1)continue;const x=X(t);el("path",{class:"problem",d:`M${x-5},${T+h}L${x+5},${T+h}L${x},${T+h-8}Z`},svg).appendChild(el("title",{})).textContent=text}
const cross=el("line",{class:"cross",y1:T,y2:T+h,visibility:"hidden"},svg),dot=el("circle",{class:"dot",r:4.5,visibility:"hidden"},svg);
const tip=document.createElement("div");tip.className="tip";box.appendChild(tip);
const hit=el("rect",{x:L,y:T,width:w,height:h,fill:"transparent"},svg);
const show=ev=>{const r=svg.getBoundingClientRect(),mx=(ev.clientX-r.left)*W/r.width;let best=0,bd=Infinity;pts.forEach((p,i)=>{const d=Math.abs(X(p[0])-mx);if(d<bd){bd=d;best=i}});
const near=data.problems.filter(q=>q[0]>=t0&&q[0]<=t1).map(q=>[Math.abs(X(q[0])-mx),q]).sort((a,b)=>a[0]-b[0])[0];
if(near&&near[0]<bd){const q=near[1],x=X(q[0]),d=new Date(q[0]*1000);cross.setAttribute("x1",x);cross.setAttribute("x2",x);cross.setAttribute("visibility","visible");dot.setAttribute("visibility","hidden");
tip.textContent="";const b=document.createElement("b");b.textContent="No value";tip.appendChild(b);const s=document.createElement("div");s.className="t";s.textContent=day(d)+" "+clock(d)+":"+pad(d.getUTCSeconds())+" UTC";tip.appendChild(s);const o=document.createElement("div");o.className="p";o.textContent=q[1];tip.appendChild(o);
tip.style.display="block";tip.style.left=(x/W*100)+"%";tip.style.top=((T+h-10)/H*100)+"%";return}
const p=pts[best],x=X(p[0]),yy=Y(p[1]);for(const [k,v] of [["x1",x],["x2",x]])cross.setAttribute(k,v);dot.setAttribute("cx",x);dot.setAttribute("cy",yy);cross.setAttribute("visibility","visible");dot.setAttribute("visibility","visible");
const d=new Date(p[0]*1000);tip.textContent="";const b=document.createElement("b");b.textContent=fmt(p[1])+unit;tip.appendChild(b);const s=document.createElement("div");s.className="t";s.textContent=day(d)+" "+clock(d)+":"+pad(d.getUTCSeconds())+" UTC";tip.appendChild(s);
const over=data.levels.filter(l=>p[1]>l.value).sort((a,b)=>b.value-a.value)[0];if(over){const o=document.createElement("div");o.style.color=over.colour;o.textContent="Above "+over.label.toLowerCase();tip.appendChild(o)}
const prob=data.problems.find(q=>Math.abs(q[0]-p[0])<1);if(prob){const o=document.createElement("div");o.className="p";o.textContent=prob[1];tip.appendChild(o)}
tip.style.display="block";tip.style.left=(x/W*100)+"%";tip.style.top=(yy/H*100)+"%"};
const hide=()=>{tip.style.display="none";cross.setAttribute("visibility","hidden");dot.setAttribute("visibility","hidden")};
hit.addEventListener("pointermove",show);hit.addEventListener("pointerdown",show);hit.addEventListener("pointerleave",hide)}
const figs=[...document.querySelectorAll("figure.chart")];const all=()=>figs.forEach(draw);all();
if(window.ResizeObserver){const ro=new ResizeObserver(es=>es.forEach(e=>draw(e.target.closest("figure.chart"))));figs.forEach(f=>ro.observe(f.querySelector(".plot")))}else addEventListener("resize",all)})();"#;
