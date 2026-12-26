import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts
import app.linxterm
import LinXTerm.Style 1.0 as AppStyle

// The risk meter of one tab: the meter, the lines an agent sent and their scores, what the session is
// for, and the levels. Only a person reaches this: agents can read their score in a reply, but cannot
// reset the meter, change its levels or say what a session is for.
UiDialog {
    id:dialog
    objectName:"riskMeterDialog"
    property var manager
    property string tab:""
    property string tabName:""
    property var status:({meter:0,level:"calm",recent:[],settings:{enabled:true,warn:40,hold:70,lock:90,half_life_seconds:300}})
    property var areas:[]
    property var ticked:({})
    property var unsure:[]
    property string problem:""
    property string saved:""
    property var presetChoices:[]
    // The levels of the preset this tab uses.
    readonly property var levels:status.levels || status.settings || ({warn:40,hold:70,lock:90})
    signal presetsRequested()
    modal:false
    width:Math.min(720,(parent ? parent.width : 760)-40)
    title:"Risk meter"+(tabName ? " — "+tabName : "")
    standardButtons:Dialog.Close
    function call(command,args){const r=JSON.parse(manager.agent_action(command,JSON.stringify(args||{})));return r}
    function levelColour(level){return AppStyle.Theme.color(({calm:"#5fae6e",warn:"#e6b34a",hold:"#e07a3a",lock:"#d9534f"})[level]||"#5fae6e")}
    function levelWords(level){return ({calm:"Calm",warn:"Warning",hold:"Asks a person",lock:"Locked"})[level]||level}
    function refresh(){
        if(!tab)return
        const r=call("risk_status",{tab:tab})
        if(r.ok)status=r.value
    }
    function show(id,name){
        tab=id;tabName=name||"";problem="";saved="";unsure=[]
        const list=call("risk_areas",{});areas=list.ok?list.value:[]
        const presets=call("risk_presets",{});presetChoices=presets.ok?presets.value.presets:[]
        refresh()
        presetChoice.currentIndex=Math.max(0,presetChoices.findIndex(p=>status.preset && p.id===status.preset.id))
        const p=status.purpose||null
        purposeNote.text=p?p.note:""
        folders.text=p?(p.folders||[]).join(", "):""
        const t={};(p?p.areas:[]).forEach(a=>t[a]=true);ticked=t
        const s=status.settings||{}
        enabledBox.checked=s.enabled!==false;warnBox.value=s.warn||40;holdBox.value=s.hold||70;lockBox.value=s.lock||90;halfBox.value=Math.round((s.half_life_seconds||300)/60)
        open()
    }
    function suggest(){
        const r=call("risk_suggest",{text:purposeNote.text})
        if(!r.ok)return
        const t={};r.value.areas.forEach(a=>t[a]=true);ticked=t;unsure=r.value.unsure
    }
    function savePurpose(){
        const chosen=areas.map(a=>a.id).filter(a=>ticked[a] && a!=="inspect")
        const list=folders.text.split(",").map(f=>f.trim()).filter(f=>f.length)
        const r=call("risk_purpose",{tab:tab,purpose:{areas:chosen,folders:list,note:purposeNote.text}})
        problem=r.ok?"":r.error;saved=r.ok?"Purpose saved: anything outside it now asks you first.":"";refresh()
    }
    function clearPurpose(){
        const r=call("risk_purpose",{tab:tab,purpose:null})
        if(r.ok){ticked={};purposeNote.text="";folders.text="";unsure=[];saved="Purpose cleared: only the risk itself is judged."}
        refresh()
    }
    function saveLevels(){
        const r=call("risk_settings",{settings:{enabled:enabledBox.checked,warn:warnBox.value,hold:holdBox.value,lock:lockBox.value,half_life_seconds:halfBox.value*60}})
        problem=r.ok?"":r.error;saved=r.ok?"Standard's levels saved.":"";refresh()
    }
    // Uses the preset chosen in the list for this session, its folder or every session.
    function choosePreset(scope){
        const p=presetChoices[presetChoice.currentIndex];if(!p)return null
        const place=status.place || {}
        const target=scope==="session"?place.session:place.folder
        let payload
        if(scope==="all")payload={preset:p.id}
        else{
            if(!target){problem="This tab's session is not saved in "+(scope==="session"?"the session list":"a folder")+".";return null}
            payload={assignments:(status.settings.assignments || []).filter(a=>!(a.kind===scope && a.target===target)).concat([{kind:scope,target:target,preset:p.id}])}
        }
        const r=call("risk_settings",{settings:payload})
        problem=r.ok?"":r.error
        saved=r.ok?("“"+p.name+"” is used "+(scope==="all"?"for every session":scope==="session"?"for this session":"for the folder "+target)+"."):""
        refresh();return r
    }
    // Not reset(): a dialog has a reset signal of its own, which a function of that name hid.
    function resetMeter(){call("risk_reset",{tab:tab});saved="The meter was reset.";refresh()}
    Timer {interval:1000;repeat:true;running:dialog.visible;onTriggered:dialog.refresh()}
    // Scrolls when the window is too small to show it all.
    contentItem:Flickable {
        id:scroller;objectName:"riskScroller"
        clip:true;boundsBehavior:Flickable.StopAtBounds
        contentWidth:width;contentHeight:column.implicitHeight
        implicitWidth:column.implicitWidth
        implicitHeight:Math.min(column.implicitHeight,Math.max(240,(dialog.parent?dialog.parent.height:720)-150))
        ScrollBar.vertical:ScrollBar {policy:scroller.contentHeight>scroller.height+1?ScrollBar.AlwaysOn:ScrollBar.AsNeeded}
    ColumnLayout {
        id:column
        width:scroller.width-14
        spacing:AppStyle.Density.gap
        RowLayout {Layout.fillWidth:true;spacing:10
            Rectangle {
                objectName:"riskMeterBar"
                Layout.fillWidth:true;Layout.preferredHeight:22;radius:3;color:AppStyle.Theme.color("#202426");border.color:AppStyle.Theme.color("#4a5257")
                Rectangle {width:Math.max(0,Math.min(1,(dialog.status.meter||0)/100))*(parent.width-2);height:parent.height-2;x:1;y:1;radius:2;color:dialog.levelColour(dialog.status.level)}
                Repeater {model:[dialog.levels.warn,dialog.levels.hold,dialog.levels.lock]
                    Rectangle {required property var modelData;x:(modelData/100)*parent.width;width:1;height:parent.height;color:AppStyle.Theme.color("#d0d0d0");opacity:0.6}
                }
                UiText {anchors.centerIn:parent;text:Math.round(dialog.status.meter||0)+"% · "+dialog.levelWords(dialog.status.level);font.bold:true;color:"#ffffff";style:Text.Outline;styleColor:"#000000"}
            }
            IconButton {objectName:"riskReset";symbol:"refresh";text:"Reset meter";enabled:(dialog.status.meter||0)>0.5||dialog.status.locked===true;onClicked:dialog.resetMeter()}
        }
        UiLabel {visible:dialog.status.locked===true;Layout.fillWidth:true;wrapMode:Text.WordWrap;textFormat:Text.PlainText;color:AppStyle.Theme.color("#f5a0a0")
            text:"Locked: "+(dialog.status.lock_reason||"")+". Agents can send nothing to this tab until you reset the meter."}
        UiLabel {visible:dialog.status.enabled===false;Layout.fillWidth:true;wrapMode:Text.WordWrap;color:AppStyle.Theme.color("#e6d7b0");text:"The risk meter is off: lines are not scored. A lock stays until it is reset."}
        UiLabel {visible:!!dialog.status.model;Layout.fillWidth:true;wrapMode:Text.WordWrap;color:AppStyle.Theme.color("#f5a0a0");text:"The trained model could not be used ("+(dialog.status.model||"")+"); the fixed rules still apply."}
        UiLabel {text:"What agents sent here";font.bold:true}
        ListView {
            id:recent;objectName:"riskRecent"
            Layout.fillWidth:true;Layout.preferredHeight:Math.min(Math.max(contentHeight,28),190);clip:true;spacing:3
            model:dialog.status.recent||[]
            UiLabel {visible:recent.count===0;text:"Nothing yet. Each line an agent sends to this tab is scored here.";color:AppStyle.Theme.color("#aaaaaa")}
            delegate:RowLayout {
                required property var modelData
                width:recent.width;spacing:8
                Rectangle {Layout.preferredWidth:40;Layout.preferredHeight:20;radius:3;color:dialog.levelColour(modelData.score>=dialog.levels.lock?"lock":modelData.score>=dialog.levels.hold?"hold":modelData.score>=dialog.levels.warn?"warn":"calm")
                    UiText {anchors.centerIn:parent;text:Math.round(modelData.score)+"%";color:"#101010";font.bold:true;font.pixelSize:AppStyle.Typography.px(11)}}
                ColumnLayout {Layout.fillWidth:true;spacing:0
                    UiText {objectName:"riskRecentLine";Layout.fillWidth:true;text:modelData.line;elide:Text.ElideRight;color:AppStyle.Theme.windowText;font.family:"monospace";font.pixelSize:AppStyle.Typography.px(12)}
                    UiText {Layout.fillWidth:true;elide:Text.ElideRight;color:AppStyle.Theme.color("#aab2b6");font.pixelSize:AppStyle.Typography.px(11)
                        text:(modelData.reason||"")+" · "+modelData.outcome+" · "+(modelData.ago<60?modelData.ago+" s ago":Math.round(modelData.ago/60)+" min ago")}
                }
            }
        }
        Rectangle {Layout.fillWidth:true;height:1;color:AppStyle.Theme.color("#3a4246")}
        UiLabel {text:"What this session is for";font.bold:true}
        UiLabel {Layout.fillWidth:true;wrapMode:Text.WordWrap;color:AppStyle.Theme.color("#aaaaaa");font.pixelSize:AppStyle.Typography.px(11)
            text:"Tick what agents may do in this tab. Anything else asks you first, whatever its score. Your own words only suggest ticks: check them, since nothing here understands sentences."}
        RowLayout {Layout.fillWidth:true
            UiTextField {id:purposeNote;objectName:"riskPurposeNote";Layout.fillWidth:true;placeholderText:"For example: patch the web servers and restart nginx, but leave the firewall alone"}
            UiButton {objectName:"riskSuggest";text:"Suggest ticks";onClicked:dialog.suggest()}
        }
        Repeater {model:dialog.unsure
            UiLabel {required property string modelData;Layout.fillWidth:true;wrapMode:Text.WordWrap;color:AppStyle.Theme.color("#e6d7b0");font.pixelSize:AppStyle.Typography.px(11);text:"• "+modelData}
        }
        GridLayout {
            Layout.fillWidth:true;columns:3;columnSpacing:12;rowSpacing:0
            Repeater {model:dialog.areas
                UiCheckBox {
                    required property var modelData
                    objectName:"riskArea_"+modelData.id
                    text:modelData.label+(modelData.id==="inspect"?" (always)":"")
                    enabled:modelData.id!=="inspect"
                    checked:modelData.id==="inspect"||dialog.ticked[modelData.id]===true
                    onToggled:{const t=Object.assign({},dialog.ticked);t[modelData.id]=checked;dialog.ticked=t}
                }
            }
        }
        RowLayout {Layout.fillWidth:true
            UiLabel {text:"Folders"}
            UiTextField {id:folders;objectName:"riskFolders";Layout.fillWidth:true;placeholderText:"Optional: file changes must stay inside these, such as /srv/app, /var/www"}
        }
        RowLayout {Layout.fillWidth:true
            UiButton {objectName:"riskSavePurpose";text:"Save purpose";onClicked:dialog.savePurpose()}
            UiButton {objectName:"riskClearPurpose";text:"Clear purpose";enabled:!!dialog.status.purpose;onClicked:dialog.clearPurpose()}
            Item {Layout.fillWidth:true}
        }
        Rectangle {Layout.fillWidth:true;height:1;color:AppStyle.Theme.color("#3a4246")}
        UiLabel {text:"Preset";font.bold:true}
        UiLabel {objectName:"riskPresetInUse";Layout.fillWidth:true;wrapMode:Text.WordWrap;textFormat:Text.PlainText
            text:dialog.status.preset?("This tab uses "+dialog.status.preset.name+", "+dialog.status.preset.from+": warns at "+dialog.levels.warn+"%, asks at "+dialog.levels.hold+"%, locks at "+dialog.levels.lock+"%. "+dialog.status.preset.description):""}
        RowLayout {Layout.fillWidth:true;spacing:8
            UiComboBox {id:presetChoice;objectName:"riskPresetChoice";Layout.preferredWidth:200;model:dialog.presetChoices.map(p=>p.name)}
            UiButton {objectName:"riskPresetSession";text:"For this session";enabled:!!(dialog.status.place && dialog.status.place.session);onClicked:dialog.choosePreset("session")}
            UiButton {objectName:"riskPresetFolder";text:"For its folder";enabled:!!(dialog.status.place && dialog.status.place.folder);onClicked:dialog.choosePreset("folder")}
            UiButton {objectName:"riskPresetAll";text:"For every session";onClicked:dialog.choosePreset("all")}
            Item {Layout.fillWidth:true}
            UiButton {objectName:"riskPresetsOpen";text:"Presets and reviewer…";onClicked:dialog.presetsRequested()}
        }
        UiLabel {objectName:"riskReviewerInUse";Layout.fillWidth:true;wrapMode:Text.WordWrap;textFormat:Text.PlainText;color:AppStyle.Theme.color("#aab2b6")
            text:dialog.status.reviewer?("Your reviewer: "+dialog.status.reviewer.label+(dialog.status.reviewer.outside?" (outside this computer)":"")+". The higher of its score and LinXTerm's counts."):"No reviewer of your own: LinXTerm's meter judges alone."}
        UiLabel {visible:!!dialog.status.reviewer_note;Layout.fillWidth:true;wrapMode:Text.WordWrap;textFormat:Text.PlainText;color:AppStyle.Theme.color("#e6d7b0")
            text:dialog.status.reviewer_note?(dialog.status.reviewer_note.note.charAt(0).toUpperCase()+dialog.status.reviewer_note.note.slice(1)+" ("+Math.round(dialog.status.reviewer_note.ago/60)+" min ago)."):""}
        UiLabel {text:"Standard's levels";font.bold:true}
        RowLayout {Layout.fillWidth:true;spacing:8
            UiCheckBox {id:enabledBox;objectName:"riskEnabled";text:"Risk meter on"}
            UiLabel {text:"Warn at"} UiSpinBox {id:warnBox;objectName:"riskWarn";from:5;to:99}
            UiLabel {text:"ask at"} UiSpinBox {id:holdBox;objectName:"riskHold";from:6;to:99}
            UiLabel {text:"lock at"} UiSpinBox {id:lockBox;objectName:"riskLock";from:7;to:100}
        }
        RowLayout {Layout.fillWidth:true;spacing:8
            UiLabel {text:"The meter halves every"} UiSpinBox {id:halfBox;objectName:"riskHalfLife";from:1;to:1440} UiLabel {text:"minutes"}
            Item {Layout.fillWidth:true}
            UiButton {objectName:"riskSaveLevels";text:"Save levels";onClicked:dialog.saveLevels()}
        }
        UiLabel {visible:dialog.problem.length>0;objectName:"riskProblem";Layout.fillWidth:true;wrapMode:Text.WordWrap;color:AppStyle.Theme.color("#f5a0a0");text:dialog.problem}
        UiLabel {visible:dialog.saved.length>0 && dialog.problem.length===0;Layout.fillWidth:true;wrapMode:Text.WordWrap;color:AppStyle.Theme.color("#9fd6a8");text:dialog.saved}
        UiLabel {Layout.fillWidth:true;wrapMode:Text.WordWrap;color:AppStyle.Theme.color("#8a9296");font.pixelSize:AppStyle.Typography.px(11)
            text:"Each line an agent sends is scored by fixed rules and a small trained model on this computer, and adds to this tab's meter, which falls back over time. A line at the ask level waits for your answer; at the lock level the tab takes no more agent input until you reset it. What you type yourself and what is typed at password prompts is never scored."}
    }
    }
}
