import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts
import app.linxterm
import LinXTerm.Style 1.0 as AppStyle

// Help › Check for updates. Checking connects only when the person presses Check;
// downloading and installing are each the person's choice. The manifest's signature and each
// package's SHA-256 are checked before anything is kept.
UiDialog {
    id:dialog
    objectName:"UpdatesDialog"
    property var manager
    property var view:({job:{phase:"idle"},ready:false})
    property string error:""
    readonly property var job:view.job || {phase:"idle"}
    readonly property var offer:job.offer || null
    // Whether Ubuntu brings new versions of the installed .deb: on, off or none. Empty for every other package.
    readonly property string ubuntu:view.ubuntu || ""
    // LinXTerm's own check, for every other package and wherever an address is set for it.
    readonly property bool ownCheck:view.store!==true && (view.ready===true || !ubuntu)
    signal configureRequested()
    component HelpText: UiLabel { textFormat:Text.PlainText; wrapMode:Text.WordWrap; Layout.fillWidth:true; color:AppStyle.Theme.color("#aaaaaa"); font.pixelSize:AppStyle.Typography.px(11) }
    modal:false;title:"Updates";standardButtons:Dialog.NoButton
    function call(name,args){return JSON.parse(manager.action(name,JSON.stringify(args||{})))}
    function refresh(){const r=call("update_status");if(r.ok && JSON.stringify(r.value)!==JSON.stringify(view))view=r.value;return r}
    function act(name,args){const r=call(name,args);if(!r.ok)error=r.error;else{error="";refresh();watch.start()}return r}
    function check(){return act("update_check")}
    function download(){return act("update_download",{agreed:true})}
    function install(){return act("update_install",{agreed:true})}
    onAboutToShow:{error="";refresh()}
    onClosed:watch.stop()
    Timer { id:watch; interval:400; repeat:true; onTriggered:{dialog.refresh();if(!["checking","downloading"].includes(dialog.job.phase))stop()} }
    contentItem: ColumnLayout { spacing:10
        // From the Microsoft Store: it updates LinXTerm, and this window only says so.
        HelpText { objectName:"UpdatesFromStore"; visible:dialog.view.store===true; text:"This is LinXTerm " + (dialog.view.current || "") + " from the Microsoft Store, which keeps it up to date. To look for an update now, open the Store's own list." }
        IconButton { visible:dialog.view.store===true; symbol:"globe"; text:"Open the Microsoft Store"; onClicked:Qt.openUrlExternally("ms-windows-store://downloadsandupdates") }
        // The .deb on Ubuntu: with LinXTerm's update source, apt brings each new version.
        HelpText { objectName:"UpdatesFromUbuntu"; visible:dialog.ubuntu.length>0
            text:"This is LinXTerm " + (dialog.view.current || "") + ". " + (dialog.ubuntu==="on" ? "New versions come with Ubuntu's own updates, from LinXTerm's update source. To look now, open Software Updater, or Discover on Kubuntu."
                : dialog.ubuntu==="off" ? "LinXTerm's update source is switched off, as happens when Ubuntu itself is upgraded. Add it again, and new versions come with Ubuntu's own updates as before."
                : "New versions can come with Ubuntu's own updates: add LinXTerm's update source once.") }
        IconButton { objectName:"UpdatesUbuntuHelp"; visible:["none","off"].includes(dialog.ubuntu); symbol:"globe"; text:"How to add it"; onClicked:Qt.openUrlExternally("https://github.com/XantorAmnobius/LinXTerm-Public/blob/main/docs/getting-started.md#updates-on-ubuntu") }
        HelpText { visible:dialog.ownCheck; text:"This is LinXTerm " + (dialog.view.current || "") + ". LinXTerm connects to check only when you press Check, or at start if you turned that on in Configuration. Updates come from the "+(dialog.view.built_in ? "LinXTerm project, or the address in Configuration," : "address in Configuration")+" and must be signed with its key." }
        HelpText { visible:!dialog.view.ready && dialog.ownCheck; text:"No update address and key are set yet. They are set in Configuration › Updates once LinXTerm's updates are published." }
        IconButton { visible:!dialog.view.ready && dialog.ownCheck; symbol:"settings"; text:"Configuration…"; onClicked:{dialog.close();dialog.configureRequested()} }
        UiLabel { objectName:"UpdatesPhase"; visible:dialog.ownCheck; Layout.fillWidth:true; wrapMode:Text.WordWrap; textFormat:Text.PlainText
            text:({idle:"Not checked yet.",checking:"Checking…",checked:dialog.offer && dialog.offer.newer ? "LinXTerm "+dialog.offer.version+" is available"+(dialog.offer.released?", released "+dialog.offer.released:"")+"." : "LinXTerm is up to date.",downloading:"Downloading: "+Math.round(dialog.job.received/1024)+" of "+Math.round(dialog.job.total/1024)+" KB",downloaded:"Downloaded and checked: "+dialog.job.path,failed:"The last try did not work."})[dialog.job.phase] || dialog.job.phase }
        HelpText { visible:!!dialog.offer && dialog.offer.newer && !!dialog.offer.notes; text:dialog.offer ? dialog.offer.notes : "" }
        HelpText { visible:!!dialog.offer && dialog.offer.newer && !dialog.offer.package; text:"This update has no package for this kind of computer." }
        RowLayout {
            visible:dialog.ownCheck
            IconButton { objectName:"UpdatesCheck"; symbol:"refresh"; text:"Check"; enabled:dialog.view.ready && !["checking","downloading"].includes(dialog.job.phase); onClicked:dialog.check() }
            IconButton { objectName:"UpdatesDownload"; symbol:"download"; text:"Download"; visible:dialog.job.phase==="checked" && !!dialog.offer && dialog.offer.newer && !!dialog.offer.package; onClicked:dialog.download() }
            IconButton { symbol:"cancel"; text:"Stop"; visible:dialog.job.phase==="downloading"; onClicked:dialog.call("update_cancel") }
            IconButton { objectName:"UpdatesInstall"; symbol:"accept"; text:"Install…"; visible:dialog.job.phase==="downloaded"; onClicked:dialog.install() }
        }
        UiLabel { objectName:"UpdatesError"; visible:(dialog.error || dialog.job.error || "").length>0; text:dialog.error || dialog.job.error || ""; textFormat:Text.PlainText; wrapMode:Text.WordWrap; Layout.fillWidth:true; color:AppStyle.Theme.color("#e4b16b") }
        DialogButtonBox { Layout.fillWidth:true; standardButtons:DialogButtonBox.Close; onRejected:dialog.close() }
    }
}
