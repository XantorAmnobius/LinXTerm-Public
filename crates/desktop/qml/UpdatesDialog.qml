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
        HelpText { text:"This is LinXTerm " + (dialog.view.current || "") + ". LinXTerm connects to check only when you press Check, or at start if you turned that on in Configuration. Updates come from the "+(dialog.view.built_in ? "LinXTerm project, or the address in Configuration," : "address in Configuration")+" and must be signed with its key." }
        HelpText { visible:!dialog.view.ready; text:"No update address and key are set yet. They are set in Configuration › Updates once LinXTerm's updates are published." }
        IconButton { visible:!dialog.view.ready; symbol:"settings"; text:"Configuration…"; onClicked:{dialog.close();dialog.configureRequested()} }
        UiLabel { objectName:"UpdatesPhase"; Layout.fillWidth:true; wrapMode:Text.WordWrap; textFormat:Text.PlainText
            text:({idle:"Not checked yet.",checking:"Checking…",checked:dialog.offer && dialog.offer.newer ? "LinXTerm "+dialog.offer.version+" is available"+(dialog.offer.released?", released "+dialog.offer.released:"")+"." : "LinXTerm is up to date.",downloading:"Downloading: "+Math.round(dialog.job.received/1024)+" of "+Math.round(dialog.job.total/1024)+" KB",downloaded:"Downloaded and checked: "+dialog.job.path,failed:"The last try did not work."})[dialog.job.phase] || dialog.job.phase }
        HelpText { visible:!!dialog.offer && dialog.offer.newer && !!dialog.offer.notes; text:dialog.offer ? dialog.offer.notes : "" }
        HelpText { visible:!!dialog.offer && dialog.offer.newer && !dialog.offer.package; text:"This update has no package for this kind of computer." }
        RowLayout {
            IconButton { objectName:"UpdatesCheck"; symbol:"refresh"; text:"Check"; enabled:dialog.view.ready && !["checking","downloading"].includes(dialog.job.phase); onClicked:dialog.check() }
            IconButton { objectName:"UpdatesDownload"; symbol:"download"; text:"Download"; visible:dialog.job.phase==="checked" && !!dialog.offer && dialog.offer.newer && !!dialog.offer.package; onClicked:dialog.download() }
            IconButton { symbol:"cancel"; text:"Stop"; visible:dialog.job.phase==="downloading"; onClicked:dialog.call("update_cancel") }
            IconButton { objectName:"UpdatesInstall"; symbol:"accept"; text:"Install…"; visible:dialog.job.phase==="downloaded"; onClicked:dialog.install() }
        }
        UiLabel { objectName:"UpdatesError"; visible:(dialog.error || dialog.job.error || "").length>0; text:dialog.error || dialog.job.error || ""; textFormat:Text.PlainText; wrapMode:Text.WordWrap; Layout.fillWidth:true; color:AppStyle.Theme.color("#e4b16b") }
        DialogButtonBox { Layout.fillWidth:true; standardButtons:DialogButtonBox.Close; onRejected:dialog.close() }
    }
}
