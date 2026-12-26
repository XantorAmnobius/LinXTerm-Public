import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts
import app.linxterm
import LinXTerm.Style 1.0 as AppStyle

// Sharing a terminal tab with another person. Nothing is shared until the person
// presses Share; the invitation holds the address, the certificate's fingerprint and a one-time
// code. Each guest waits here for the person's answer: to watch, to type, or not at all.
UiDialog {
    id:dialog
    objectName:"ShareTabDialog"
    property var manager
    property string tabId:""
    property string tabName:""
    property var share:null
    property string error:""
    readonly property var guests:share && share.status ? share.status.guests : []
    readonly property bool sharing:!!share && !!share.status && !share.status.stopped
    signal copyRequested(string text)
    component HelpText: UiLabel { textFormat:Text.PlainText; wrapMode:Text.WordWrap; Layout.fillWidth:true; color:AppStyle.Theme.color("#aaaaaa"); font.pixelSize:AppStyle.Typography.px(11) }
    modal:false;title:"Share this tab";standardButtons:Dialog.NoButton
    function call(name,args){return JSON.parse(manager.action(name,JSON.stringify(args||{})))}
    function openFor(id,name){
        tabId=id;tabName=name;error=""
        const r=call("share_status",{id:id})
        share=r.ok?r.value:null
        open();refreshTimer.start()
    }
    function start(){
        const r=call("share_start",{id:tabId,address:["local","all"][addressBox.currentIndex],port:Number(portField.text)||0})
        if(!r.ok){error=r.error;return r}
        error="";share=r.value;return r
    }
    function refresh(){
        if(!share)return
        const r=call("share_status",{id:tabId})
        if(r.ok){if(JSON.stringify(r.value)!==JSON.stringify(share))share=r.value}else share=null
    }
    function answer(guest,how){
        const r=how==="refuse"?call("share_refuse",{id:tabId,guest:guest}):call("share_admit",{id:tabId,guest:guest,typing:how==="type"})
        if(!r.ok)error=r.error;else{error="";refresh()}
        return r
    }
    function typing(guest,allowed){const r=call("share_typing",{id:tabId,guest:guest,typing:allowed});if(!r.ok)error=r.error;else refresh();return r}
    function stopSharing(){const r=call("share_stop",{id:tabId});share=null;return r}
    onClosed:refreshTimer.stop()
    Timer { id:refreshTimer; interval:700; repeat:true; onTriggered:dialog.refresh() }
    contentItem: ColumnLayout { spacing:10
        HelpText { Layout.fillWidth:true; text:"Share " + dialog.tabName + " with another person using LinXTerm. They see this tab as it is and as it changes; they type in it only if you let them. Each guest waits for your answer here. Closing the tab ends the sharing." }
        GridLayout { columns:2; Layout.fillWidth:true; visible:!dialog.sharing
            IconLabel { symbol:"network"; text:"Reachable from" }
            UiComboBox { id:addressBox; objectName:"ShareAddress"; model:["This computer only (127.0.0.1)","Other computers on the network"]; Layout.fillWidth:true }
            IconLabel { symbol:"ports"; text:"Port (empty for any)" }
            UiTextField { id:portField; objectName:"SharePort"; validator:IntValidator{bottom:0;top:65535} Layout.fillWidth:true }
        }
        IconButton { objectName:"ShareStart"; symbol:"connect"; text:"Share"; visible:!dialog.sharing; onClicked:dialog.start() }
        ColumnLayout { visible:dialog.sharing; Layout.fillWidth:true; spacing:6
            IconLabel { symbol:"key"; text:"Invitation: give it to the person you share with, by a way you trust" }
            RowLayout { Layout.fillWidth:true
                UiTextField { objectName:"ShareInvitation"; readOnly:true; text:dialog.share?dialog.share.invitation:""; Layout.fillWidth:true; Accessible.name:"Invitation" }
                IconButton { symbol:"copy"; text:"Copy"; onClicked:dialog.copyRequested(dialog.share.invitation) }
            }
            HelpText { Layout.fillWidth:true; text:dialog.share ? "Listening on " + dialog.share.status.listening + ", port " + dialog.share.status.port + ". Anyone with the invitation can ask to join; five wrong codes end the sharing." : "" }
            UiLabel { text:dialog.guests.length ? "Guests" : "No guests yet."; font.bold:dialog.guests.length>0 }
            Repeater { model:dialog.guests
                RowLayout { Layout.fillWidth:true
                    required property var modelData
                    UiLabel { text:modelData.name + " (" + modelData.from + ")" + (modelData.phase==="asking" ? " asks to join" : modelData.can_type ? " is typing too" : " is watching"); Layout.fillWidth:true; elide:Text.ElideRight }
                    IconButton { objectName:"ShareWatch"+modelData.id; text:"Let watch"; visible:modelData.phase==="asking"; onClicked:dialog.answer(modelData.id,"watch") }
                    IconButton { objectName:"ShareType"+modelData.id; text:"Let type"; visible:modelData.phase==="asking"; onClicked:dialog.answer(modelData.id,"type") }
                    UiCheckBox { text:"May type"; visible:modelData.phase!=="asking"; checked:modelData.can_type; onClicked:dialog.typing(modelData.id,checked) }
                    IconButton { objectName:"ShareRefuse"+modelData.id; symbol:"close"; text:modelData.phase==="asking" ? "Refuse" : "Send away"; onClicked:dialog.answer(modelData.id,"refuse") }
                }
            }
            IconButton { objectName:"ShareStop"; symbol:"stop"; text:"Stop sharing"; onClicked:dialog.stopSharing() }
        }
        UiLabel { objectName:"ShareError"; visible:dialog.error.length>0; text:dialog.error; textFormat:Text.PlainText; wrapMode:Text.WordWrap; Layout.fillWidth:true; color:AppStyle.Theme.color("#e4b16b") }
        DialogButtonBox { Layout.fillWidth:true; standardButtons:DialogButtonBox.Close; onRejected:dialog.close() }
    }
}
