import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts
import app.linxterm
import LinXTerm.Style 1.0 as AppStyle

// Unix tools and packages: the Unix environments on this computer, each opening a
// shell in a tab; a package manager's search, install, remove or update run in a tab, where the
// command shows and any password is typed by the person; and BusyBox for Windows, downloaded only
// when the person agrees to the question shown here.
UiDialog {
    id:dialog
    objectName:"PackagesDialog"
    property var manager
    property var view:({environments:[],busybox:{}})
    property int chosen:0
    property string error:""
    readonly property var environments:view.environments || []
    readonly property var environment:environments[chosen] || null
    readonly property var busybox:view.busybox || {}
    signal tabOpened(string id)
    component HelpText: UiLabel { textFormat:Text.PlainText; wrapMode:Text.WordWrap; Layout.fillWidth:true; color:AppStyle.Theme.color("#aaaaaa"); font.pixelSize:AppStyle.Typography.px(11) }
    modal:false;title:"Unix tools and packages";standardButtons:Dialog.NoButton
    function call(name,args){return JSON.parse(manager.action(name,JSON.stringify(args||{})))}
    function refresh(){const r=call("unixtools_list");if(!r.ok){error=r.error;return r}if(JSON.stringify(r.value)!==JSON.stringify(view))view=r.value;chosen=Math.min(chosen,Math.max(0,environments.length-1));return r}
    function shell(){if(!environment)return {ok:false};const r=call("unixtools_shell",{id:environment.id});if(!r.ok)error=r.error;else{error="";tabOpened(r.value)}return r}
    function run(job){if(!environment)return {ok:false};const r=call("unixtools_package",{id:environment.id,job:job,package:packageField.text});if(!r.ok)error=r.error;else{error="";tabOpened(r.value)}return r}
    function download(){const r=call("unixtools_busybox_install",{agreed:true});if(!r.ok)error=r.error;else{error="";refresh();watch.start()}return r}
    function removeBusybox(){const r=call("unixtools_busybox_remove");if(!r.ok)error=r.error;else{error="";refresh()}return r}
    onAboutToShow:{error="";refresh()}
    onClosed:watch.stop()
    Timer { id:watch; interval:500; repeat:true; onTriggered:{dialog.refresh();if(!dialog.busybox.downloading){stop();if(dialog.busybox.error)dialog.error=dialog.busybox.error}} }
    contentItem: ColumnLayout { spacing:10
        HelpText { text:"LinXTerm uses the Unix environments already on this computer. A shell or a package manager's job opens in a tab of its own, where you see the command; when it asks for a password, you type it there." }
        RowLayout { Layout.fillWidth:true
            IconLabel { symbol:"terminal"; text:"Environment" }
            UiComboBox { id:environmentBox; objectName:"PackagesEnvironment"; Layout.fillWidth:true; model:dialog.environments.map(e=>e.name+(e.manager?" ("+e.manager+")":"")); currentIndex:dialog.chosen; onActivated:function(i){dialog.chosen=i} }
            IconButton { objectName:"PackagesShell"; symbol:"terminal"; text:"Open a shell"; enabled:!!dialog.environment; onClicked:dialog.shell() }
        }
        HelpText { visible:dialog.environments.length===0; text:Qt.platform.os==="windows" ? "No Unix environment was found: Git for Windows, MSYS2, Cygwin or a WSL distribution, or BusyBox below." : "No shell was found." }
        RowLayout { Layout.fillWidth:true; enabled:!!dialog.environment && !!dialog.environment.manager
            IconLabel { symbol:"packages"; text:"Package" }
            UiTextField { id:packageField; objectName:"PackagesName"; placeholderText:"name, such as htop"; maximumLength:128; Layout.fillWidth:true; onAccepted:dialog.run("search") }
            IconButton { objectName:"PackagesSearch"; symbol:"find"; text:"Search"; onClicked:dialog.run("search") }
            IconButton { objectName:"PackagesInstall"; symbol:"download"; text:"Install"; onClicked:dialog.run("install") }
            IconButton { objectName:"PackagesRemove"; symbol:"delete"; text:"Remove"; onClicked:dialog.run("remove") }
            IconButton { objectName:"PackagesUpdate"; symbol:"refresh"; text:"Update all"; onClicked:dialog.run("update") }
        }
        HelpText { visible:!!dialog.environment && !dialog.environment.manager; text:dialog.environment ? dialog.environment.name+" has no package manager LinXTerm runs; use its own installer." : "" }
        GroupBox { title:"BusyBox for Windows"; Layout.fillWidth:true; visible:!!dialog.busybox.offered
            ColumnLayout { anchors.fill:parent; spacing:6
                HelpText { objectName:"BusyboxQuestion"; visible:!dialog.busybox.installed; text:dialog.busybox.question || "" }
                HelpText { visible:!!dialog.busybox.installed; text:"Downloaded: "+(dialog.busybox.installed || "")+". It appears above as an environment; its source is at "+((dialog.busybox.offered || {}).source || "")+"." }
                UiLabel { visible:!!dialog.busybox.downloading; text:"Downloading: "+Math.round((dialog.busybox.received || 0)/1024)+" KB" }
                RowLayout {
                    IconButton { objectName:"BusyboxDownload"; symbol:"download"; text:"Yes, download it"; visible:!dialog.busybox.installed && !dialog.busybox.downloading; onClicked:dialog.download() }
                    IconButton { symbol:"cancel"; text:"Stop"; visible:!!dialog.busybox.downloading; onClicked:dialog.call("unixtools_busybox_cancel") }
                    IconButton { objectName:"BusyboxRemove"; symbol:"delete"; text:"Remove BusyBox"; visible:!!dialog.busybox.installed; onClicked:dialog.removeBusybox() }
                }
            }
        }
        UiLabel { objectName:"PackagesError"; visible:dialog.error.length>0; text:dialog.error; textFormat:Text.PlainText; wrapMode:Text.WordWrap; Layout.fillWidth:true; color:AppStyle.Theme.color("#e4b16b") }
        DialogButtonBox { Layout.fillWidth:true; standardButtons:DialogButtonBox.Close; onRejected:dialog.close() }
    }
}
