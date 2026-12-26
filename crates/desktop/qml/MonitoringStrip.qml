import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts
import QtQuick.Dialogs as NativeDialogs
import app.linxterm
import LinXTerm.Style 1.0 as AppStyle

Rectangle {
    id: strip
    property var manager
    property string activeId: ""
    property bool sshSelected: false
    property var state: ({enabled:false})
    readonly property var allFields: ["host","os","cpu","load","procs","ram","swap","temp","files","users","upload","download","uptime","disk","nfs"]
    property var fields: ["host","cpu","load","ram","upload","download","uptime","disk"]
    property var history: []
    property int lastSequence: 0
    property string error: ""
    readonly property var sample: state.sample || ({})
    signal copyRequested(string text)
    visible: sshSelected && !!state.enabled
    implicitHeight: visible ? Math.max(29,AppStyle.Density.height) : 0
    color: AppStyle.Theme.color("#202b30"); border.color: AppStyle.Theme.color("#52616a")
    function poll() {
        if(!sshSelected || !activeId.length){state={enabled:false};return}
        const result=JSON.parse(manager.sftp_action("services",JSON.stringify({id:activeId}),""))
        if(result.ok) {
            state=result.monitoring || ({enabled:false})
            if(!state.sample){history=[];lastSequence=0;graph.requestPaint()}
            if(state.sequence!==lastSequence && sample.cpu_percent!==null && sample.cpu_percent!==undefined) {
                history=history.concat([sample.cpu_percent]).slice(-30);lastSequence=state.sequence;graph.requestPaint()
            }
        } else state={enabled:false}
    }
    function bytes(n) {if(n===null || n===undefined)return "—";const units=["B","KiB","MiB","GiB","TiB"];let i=0;while(n>=1024 && i<units.length-1){n/=1024;i++}return n.toFixed(i?1:0)+" "+units[i]}
    function rate(key){const n=sample.network || [];return n.length && n.every(v=>v[key]!==null)?bytes(n.reduce((s,v)=>s+v[key],0))+"/s":"—"}
    function text(key) {
        if(key==="host")return sample.hostname || "Host —"
        if(key==="cpu")return "CPU "+(sample.cpu_percent===null || sample.cpu_percent===undefined?"—":sample.cpu_percent.toFixed(1)+"%")
        if(key==="ram")return "RAM "+(sample.memory?bytes(sample.memory.used)+" / "+bytes(sample.memory.total):"—")
        if(key==="upload")return "↑ "+rate("send_per_second")
        if(key==="download")return "↓ "+rate("receive_per_second")
        if(key==="load"){const l=sample.load;return l?"Load "+l.one.toFixed(2)+" "+l.five.toFixed(2)+" "+l.fifteen.toFixed(2):"Load —"}
        if(key==="swap"){const m=sample.memory;return m && m.swap_total?"Swap "+bytes(m.swap_used)+" / "+bytes(m.swap_total):m?"No swap":"Swap —"}
        if(key==="temp"){const t=sample.temperatures||[];return t.length?"Temp "+Math.max.apply(null,t.map(z=>z.celsius)).toFixed(0)+"°C":"Temp —"}
        if(key==="procs"){const l=sample.load;return l?"Processes "+l.running+"/"+l.processes:"Processes —"}
        if(key==="files"){const f=sample.open_files;return f?"Files "+f.open:"Files —"}
        if(key==="users"){const u=sample.users;return u?"Users "+u.names.length:"Users —"}
        if(key==="os")return sample.os_name?sample.os_name+(sample.kernel?" · "+sample.kernel:""):"OS —"
        if(key==="uptime"){const s=sample.uptime_seconds;return s===null || s===undefined?"Up —":"Up "+Math.floor(s/86400)+"d "+Math.floor(s%86400/3600)+"h "+Math.floor(s%3600/60)+"m"}
        if(key==="nfs"){const n=sample.network_mounts;return !n?"Network —":n.length?"Network "+n.map(m=>m.path).slice(0,2).join("  ")+(n.length>2?"  +"+(n.length-2):""):"No network mounts"}
        const disks=sample.disks || [],shown=disks.slice(0,3).map(d=>d.path+" "+(d.total?(100*d.used/d.total).toFixed(0)+"%":"—")).join("  ")
        return shown?shown+(disks.length>3?"  +"+(disks.length-3):""):"Disk —"
    }
    function details(key) {
        if(key==="ram" && sample.memory){const m=sample.memory;return "Total RAM: "+bytes(m.total)+"\nUsed (total − available): "+bytes(m.used)+"\nAvailable: "+bytes(m.available)+"\nCached: "+bytes(m.cached)+"\nBuffers: "+bytes(m.buffers)}
        if(key==="upload" || key==="download")return (sample.network || []).map(n=>n.interface+"\nReceived: "+bytes(n.received)+" · errors "+n.receive_errors+" · dropped "+n.receive_dropped+"\nSent: "+bytes(n.sent)+" · errors "+n.send_errors+" · dropped "+n.send_dropped).join("\n\n") || "Network unavailable. Loopback is excluded."
        if(key==="disk")return (sample.disks || []).map(d=>d.path+"\nUsed: "+bytes(d.used)+" / "+bytes(d.total)+"\nAvailable: "+bytes(d.available)).join("\n\n") || "Local disk information unavailable."
        if(key==="uptime")return sample.uptime_seconds===undefined?"Waiting for uptime":sample.uptime_seconds+" seconds"
        if(key==="cpu")return "CPU busy time between samples; first sample establishes a baseline."+(sample.cores?"\n"+sample.cores+(sample.cores===1?" processor":" processors"):"")
        if(key==="load"){const l=sample.load;return l?"Processes waiting to run, on average over 1, 5 and 15 minutes"+(sample.cores?", on "+sample.cores+" processors":"")+".\n"+l.running+" running of "+l.processes+" processes.":"Waiting for /proc/loadavg"}
        if(key==="swap"){const m=sample.memory;return m?"Swap used: "+bytes(m.swap_used)+"\nSwap total: "+bytes(m.swap_total):"Waiting for /proc/meminfo"}
        if(key==="temp")return (sample.temperatures||[]).map(z=>z.name+": "+z.celsius.toFixed(1)+"°C").join("\n")||"No thermal zones are reported. Virtual machines often have none."
        if(key==="procs"){const l=sample.load;return l?l.running+" running of "+l.processes+" processes and threads.":"Waiting for /proc/loadavg"}
        if(key==="files"){const f=sample.open_files;return f?f.open+" open file handles"+(f.max<1e15?" of at most "+f.max:"")+".":"Waiting for /proc/sys/fs/file-nr"}
        if(key==="users"){const u=sample.users;return u?(u.names.join(", ")||"Nobody is signed in.")+"\n"+u.sessions+(u.sessions===1?" login session.":" login sessions."):"No login records (/run/utmp) are readable."}
        if(key==="nfs"){const n=sample.network_mounts;return !n?"Waiting for /proc/mounts":n.length?n.map(m=>m.path+"
"+m.kind+" from "+m.source).join("

")+"

Listed, not measured: a hung server would stall the measurement.":"No NFS, SMB or other network filesystems are mounted."}
        if(key==="os")return (sample.os_name||"Unknown system")+"\nKernel: "+(sample.kernel||"unknown")
        return "Sample: "+(sample.sampled_at?new Date(sample.sampled_at*1000).toLocaleString():"waiting")
    }
    function exported(){return JSON.stringify({connection_id:activeId,monitoring:state},null,2)+"\n"}
    function copySnapshot(){copyRequested(exported())}
    function saveSnapshot(path,content){const r=JSON.parse(manager.action("save_text",JSON.stringify({path:path,text:content})));error=r.ok?"":r.error;return r.ok}
    signal fieldsChosen(var chosen)
    function toggleField(key){fields=fields.includes(key)?fields.filter(f=>f!==key):allFields.filter(f=>f===key || fields.includes(f));fieldsChosen(fields)}
    onActiveIdChanged:{state={enabled:false};history=[];lastSequence=0;error="";poll()}
    onSshSelectedChanged:poll()
    Timer {interval:500;repeat:true;running:strip.sshSelected;onTriggered:strip.poll()}
    Flickable {
        anchors.fill:parent;anchors.rightMargin:32;clip:true;contentWidth:metrics.implicitWidth;contentHeight:height;flickableDirection:Flickable.HorizontalFlick
        RowLayout {id:metrics;height:parent.height;spacing:AppStyle.Density.gap
            Item {width:4}
            Repeater {model:strip.fields
                RowLayout {required property string modelData;required property int index;spacing:AppStyle.Density.gap
                    // A thin divider between readings, so each section stands apart.
                    Rectangle {objectName:"monitoringDivider";visible:index>0;Layout.preferredWidth:1;Layout.preferredHeight:Math.round(strip.height*0.55);Layout.alignment:Qt.AlignVCenter;color:AppStyle.Theme.color("#5f5f5f")}
                    UiLabel {text:strip.text(modelData);textFormat:Text.PlainText;font.pixelSize:AppStyle.Typography.px(11);color:AppStyle.Theme.color("#dedede")
                        ToolTip.visible:hover.hovered;ToolTip.delay:700;ToolTip.text:strip.details(modelData)
                        HoverHandler {id:hover}
                    }
                }
            }
            Canvas {id:graph;visible:strip.fields.includes("cpu");width:64;height:20
                onPaint:{const c=getContext("2d");c.clearRect(0,0,width,height);c.strokeStyle=AppStyle.Theme.color("#83b898");c.beginPath();strip.history.forEach((v,i)=>{const x=i*width/29,y=height-v*height/100;if(i)c.lineTo(x,y);else c.moveTo(x,y)});c.stroke()}
            }
            UiLabel {text:strip.error || (strip.state.phase==="ready"?"":strip.state.phase || "waiting");font.pixelSize:AppStyle.Typography.px(10);color:AppStyle.Theme.color("#e4b16b");ToolTip.visible:phaseHover.hovered;ToolTip.text:(strip.sample.errors || []).join("\n");HoverHandler {id:phaseHover}}
        }
        MouseArea {anchors.fill:parent;acceptedButtons:Qt.RightButton;onClicked:options.popup()}
    }
    UiToolButton {anchors.right:parent.right;height:parent.height;width:30;icon.source:AppStyle.Theme.icon("settings");icon.color:"transparent";icon.width:16;icon.height:16;ToolTip.visible:hovered;ToolTip.text:"Monitoring fields and snapshot";onClicked:options.popup()}
    // Each field's icon in the menu.
    readonly property var fieldSymbols:({host:"servers",os:"system",cpu:"cpu",load:"chart",ram:"memory",swap:"transfer",procs:"processes",temp:"temperature",files:"files",users:"user",upload:"upload",download:"download",uptime:"clock",disk:"drive",nfs:"network"})
    IconMenu {id:options;objectName:"MonitoringMenu"
        IconMenuItem {symbol:"copy";text:"Copy monitoring snapshot";enabled:!!strip.state.sample;onTriggered:strip.copySnapshot()}
        IconMenuItem {symbol:"save";text:"Save snapshot…";enabled:!!strip.state.sample;onTriggered:{saveDialog.content=strip.exported();saveDialog.open()}}
        IconMenuItem {objectName:"MonitoringProcesses";symbol:"processes";text:"Top processes…";enabled:!!strip.state.sample;onTriggered:processes.show()}
        MenuSeparator {}
        Repeater {model:[{key:"host",label:"Host"},{key:"os",label:"System and kernel"},{key:"cpu",label:"CPU"},{key:"load",label:"Load average"},{key:"ram",label:"RAM"},{key:"swap",label:"Swap"},{key:"procs",label:"Processes"},{key:"temp",label:"Temperature"},{key:"files",label:"Open files"},{key:"users",label:"Signed-in users"},{key:"upload",label:"Network upload"},{key:"download",label:"Network download"},{key:"uptime",label:"Uptime"},{key:"disk",label:"Local root/boot disks"},{key:"nfs",label:"Network filesystems"}]
            IconMenuItem {required property var modelData;objectName:"MonitoringField-"+modelData.key;symbol:strip.fieldSymbols[modelData.key] || "";text:modelData.label;checkable:true;checked:strip.fields.includes(modelData.key);onTriggered:strip.toggleField(modelData.key)}
        }
        MenuSeparator {}
        IconMenuItem {symbol:"stop";text:"Stop monitoring";onTriggered:{strip.manager.sftp_action("monitoring",JSON.stringify({id:strip.activeId,enabled:false}),"");strip.poll()}}
    }
    ProcessesDialog {id:processes;strip:strip}
    UiFileDialog {id:saveDialog;property string content:"";title:"Save monitoring snapshot";fileMode:NativeDialogs.FileDialog.SaveFile;defaultSuffix:"json";onAccepted:strip.saveSnapshot(strip.manager.local_file_path(selectedFile.toString()),content)}
}
