import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Controls as Controls
import QtQuick.Layouts
import app.linxterm
import LinXTerm.Style 1.0 as AppStyle

// Risk meter presets and the person's own reviewer. Presets are named levels with how
// much each kind of command counts; built-in ones are copied to be changed, and one is chosen for
// every session, a folder or a saved session. The reviewer is an AI the person runs, asked about
// each agent command beside the built-in meter; the higher score counts. Only a person reaches this.
UiDialog {
    id:dialog
    component PlainLabel: UiLabel { textFormat:Text.PlainText }
    component Note: UiLabel { textFormat:Text.PlainText;Layout.fillWidth:true;wrapMode:Text.WordWrap;color:AppStyle.Theme.color("#9aa2a6");font.pixelSize:AppStyle.Typography.px(11) }
    objectName:"RiskSettingsDialog"
    parent:Controls.Overlay.overlay;anchors.centerIn:parent;modal:true
    width:Math.min(940,parent ? parent.width-40 : 940)
    height:Math.min(680,parent ? parent.height-40 : 680)
    title:"Risk meter presets and reviewer"
    standardButtons:Dialog.NoButton
    required property var manager
    property var view:({presets:[],areas:[],limits:{}})
    property var work:({presets:[],assignments:[],reviewer:{}})
    property var places:({folders:[],sessions:[]})
    property int chosen:0
    property bool dirty:false
    property string problem:""
    property string notice:""
    property var testResult:null
    property bool testing:false
    readonly property var kinds:["off","open_ai","ollama","program"]
    readonly property var reviewer:work.reviewer || {}
    readonly property var presetList:{
        const own=work.presets || []
        const builtins=(view.presets || []).filter(p=>p.builtin).map(p=>p.id==="standard"?Object.assign({},p,{warn:work.warn,hold:work.hold,lock:work.lock,half_life_seconds:work.half_life_seconds}):p)
        return builtins.concat(own.map(p=>Object.assign({},p,{builtin:false})))
    }
    readonly property var preset:chosen>=0 && chosen<presetList.length ? presetList[chosen] : null
    readonly property bool editable:!!preset && !preset.builtin
    readonly property bool levelsEditable:!!preset && (!preset.builtin || preset.id==="standard")

    function call(command,args){const r=JSON.parse(manager.agent_action(command,JSON.stringify(args || {})));problem=r.ok?"":r.error;return r}
    function copy(value){return JSON.parse(JSON.stringify(value))}
    function show(){
        problem="";notice="";testResult=null;keyField.text=""
        const r=call("risk_presets",{})
        if(!r.ok){open();return r}
        view=r.value;work=copy(r.value.settings)
        const g=JSON.parse(manager.action("agent_guide_get","{}"))
        places=g.ok?{folders:g.value.folders || [],sessions:g.value.sessions || []}:{folders:[],sessions:[]}
        chosen=Math.max(0,presetList.findIndex(p=>p.id===work.preset))
        loadReviewer()
        dirty=false
        open()
        return r
    }
    function changed(next){work=next;dirty=true;notice=""}
    function presetName(id){const p=presetList.find(p=>p.id===id);return p?p.name:id}
    function choose(index){chosen=index}
    // Copies the chosen preset as a new one of the person's own, which can then be changed.
    function copyPreset(name){
        if(!preset)return false
        const base=(name || ("My "+preset.name)).trim()
        let id=base.toLowerCase().replace(/[^a-z0-9]+/g,"-").replace(/^-+|-+$/g,"").substring(0,32) || "preset"
        const taken=presetList.map(p=>p.id)
        let n=2;const root=id;while(taken.indexOf(id)>=0){id=root+"-"+n;n++}
        const made=Object.assign(copy(preset),{id:id,name:base,based_on:preset.id,builtin:undefined})
        delete made.builtin
        const next=copy(work);next.presets=(next.presets || []).concat([made]);changed(next)
        chosen=presetList.findIndex(p=>p.id===id)
        return true
    }
    function ownIndex(){return (work.presets || []).findIndex(p=>p.id===(preset?preset.id:""))}
    function setPreset(fields){
        if(!preset)return
        const next=copy(work)
        if(preset.id==="standard"){
            ["warn","hold","lock","half_life_seconds"].forEach(k=>{if(fields[k]!==undefined)next[k]=fields[k]})
        }else{
            const i=ownIndex();if(i<0)return
            next.presets[i]=Object.assign(next.presets[i],fields)
        }
        changed(next)
    }
    function setWeight(area,value){
        const i=ownIndex();if(i<0)return
        const next=copy(work);const w=Object.assign({},next.presets[i].weights || {})
        if(value===100)delete w[area];else w[area]=value
        next.presets[i].weights=w;changed(next)
    }
    function deletePreset(){
        const i=ownIndex();if(i<0)return
        const id=preset.id;const next=copy(work)
        next.presets.splice(i,1)
        next.assignments=(next.assignments || []).filter(a=>a.preset!==id)
        if(next.preset===id)next.preset="standard"
        changed(next);chosen=0
    }
    function useEverywhere(){if(!preset)return;const next=copy(work);next.preset=preset.id;changed(next)}
    function assign(kind,target,presetId){
        if(!target){problem="Choose a folder or a session.";return false}
        const next=copy(work)
        next.assignments=(next.assignments || []).filter(a=>!(a.kind===kind && a.target===target)).concat([{kind:kind,target:target,preset:presetId}])
        changed(next);return true
    }
    function unassign(index){const next=copy(work);next.assignments.splice(index,1);changed(next)}
    function placeLabel(a){
        if(a.kind==="folder")return "Folder “"+a.target+"”"
        const s=places.sessions.find(s=>s.id===a.target)
        return "Session “"+(s?s.name:a.target)+"”"+(s && s.folder?" in "+s.folder:"")
    }
    // The reviewer's form, from the settings and back.
    function loadReviewer(){
        loading=true
        const r=work.reviewer || {}
        kindChoice.currentIndex=Math.max(0,kinds.indexOf(r.kind || "off"))
        addressField.text=r.address || "";modelField.text=r.model || "";keyBox.checked=r.key===true
        programField.text=r.program || "";argumentsField.text=(r.arguments || []).join("\n")
        timeoutBox.value=r.timeout_seconds || 20;agreeBox.checked=r.outside_agreed===true
        promptField.text=r.prompt && r.prompt.trim().length ? r.prompt : (view.default_prompt || "")
        loading=false
    }
    function formReviewer(){
        const text=promptField.text
        return {kind:kinds[kindChoice.currentIndex],address:addressField.text.trim(),model:modelField.text.trim(),key:keyBox.checked,
            program:programField.text.trim(),arguments:argumentsField.text.split("\n").map(a=>a.trim()).filter(a=>a.length),
            timeout_seconds:timeoutBox.value,prompt:text.trim()===(view.default_prompt || "").trim()?"":text,outside_agreed:agreeBox.checked}
    }
    function reviewerEdited(){if(!loading){const next=copy(work);next.reviewer=formReviewer();changed(next)}}
    property bool loading:false
    function outside(){
        const kind=kinds[kindChoice.currentIndex]
        if(kind==="off")return false
        if(kind==="program")return true
        const m=addressField.text.trim().match(/^https?:\/\/(\[[^\]]*\]|[^\/:?]*)/)
        const host=m?m[1].replace(/^\[|\]$/g,""):""
        return ["localhost","127.0.0.1","::1"].indexOf(host)<0
    }
    function saveKey(){const r=call("risk_reviewer_key",{key:keyField.text});if(r.ok){keyField.text="";view=Object.assign({},view,{key_saved:r.value.saved});notice=r.value.saved?"The key is saved in the system vault.":"The key was removed from the system vault."}return r}
    function forgetKey(){keyField.text="";return saveKey()}
    function testReviewer(){
        testResult=null
        const r=call("risk_test",{reviewer:formReviewer(),key:keyField.text})
        testing=r.ok
        return r
    }
    function pollTest(){const r=call("risk_test_status",{});if(r.ok){testing=r.value.running;if(!r.value.running)testResult=r.value.result}}
    function save(){
        work=Object.assign(copy(work),{reviewer:formReviewer()})
        const r=call("risk_settings",{settings:{warn:work.warn,hold:work.hold,lock:work.lock,half_life_seconds:work.half_life_seconds,preset:work.preset,presets:work.presets,assignments:work.assignments,reviewer:work.reviewer}})
        if(r.ok){dirty=false;notice="Saved. It applies to the next line an agent sends."}
        return r
    }
    function page(index){pages.currentIndex=index}
    Timer {interval:400;repeat:true;running:dialog.visible && dialog.testing;onTriggered:dialog.pollTest()}

    contentItem:ColumnLayout {
        spacing:8
        TabBar {
            id:pages;Layout.fillWidth:true
            TabButton {objectName:"riskPresetsTab";text:"Presets"}
            TabButton {objectName:"riskChosenTab";text:"Chosen for"}
            TabButton {objectName:"riskReviewerTab";text:"Your reviewer"}
        }
        StackLayout {
            Layout.fillWidth:true;Layout.fillHeight:true;currentIndex:pages.currentIndex
            // Presets: the list, and the chosen one's levels and weights.
            RowLayout {
                spacing:10
                ColumnLayout {
                    Layout.preferredWidth:250;Layout.fillHeight:true
                    ListView {
                        id:presetView;objectName:"riskPresetList"
                        Layout.fillWidth:true;Layout.fillHeight:true;clip:true;spacing:2
                        model:dialog.presetList
                        delegate:Rectangle {
                            required property var modelData;required property int index
                            width:presetView.width;height:Math.max(30,row.implicitHeight+8);radius:3
                            color:index===dialog.chosen?AppStyle.Theme.color("#2f4a5c"):"transparent"
                            RowLayout {id:row;anchors.fill:parent;anchors.margins:4
                                PlainLabel {Layout.fillWidth:true;elide:Text.ElideRight;text:modelData.name+(modelData.id===dialog.work.preset?"  · every session":"")}
                                PlainLabel {text:modelData.builtin?"built-in":"yours";color:AppStyle.Theme.color("#9aa2a6");font.pixelSize:AppStyle.Typography.px(11)}
                            }
                            MouseArea {anchors.fill:parent;onClicked:dialog.choose(index)}
                        }
                    }
                    RowLayout {
                        IconButton {objectName:"riskPresetCopy";symbol:"copy";text:"Copy";enabled:!!dialog.preset;onClicked:dialog.copyPreset("")}
                        IconButton {objectName:"riskPresetDelete";symbol:"delete";text:"Delete";enabled:dialog.editable;onClicked:dialog.deletePreset()}
                    }
                }
                ScrollView {
                    Layout.fillWidth:true;Layout.fillHeight:true;clip:true
                    contentWidth:availableWidth
                    ColumnLayout {
                        width:parent.width;spacing:6
                        RowLayout {Layout.fillWidth:true
                            PlainLabel {text:"Name"}
                            UiTextField {objectName:"riskPresetName";Layout.fillWidth:true;enabled:dialog.editable;text:dialog.preset?dialog.preset.name:"";onEditingFinished:if(dialog.editable && text!==dialog.preset.name)dialog.setPreset({name:text})}
                        }
                        UiTextField {objectName:"riskPresetDescription";Layout.fillWidth:true;enabled:dialog.editable;placeholderText:"What it is for";text:dialog.preset?dialog.preset.description:"";onTextChanged:if(!activeFocus)cursorPosition=0;onActiveFocusChanged:if(!activeFocus)cursorPosition=0;onEditingFinished:if(dialog.editable && text!==dialog.preset.description)dialog.setPreset({description:text})}
                        Note {visible:!!dialog.preset && dialog.preset.builtin && dialog.preset.id!=="standard";text:"A built-in preset. Copy it to change its levels or weights."}
                        Note {visible:!!dialog.preset && dialog.preset.id==="standard";text:"Standard uses the levels you set before presets existed, with every kind of command counting as it scores."}
                        RowLayout {spacing:8
                            PlainLabel {text:"Warn at"} UiSpinBox {objectName:"riskPresetWarn";from:5;to:99;enabled:dialog.levelsEditable;value:dialog.preset?dialog.preset.warn:40;onValueModified:dialog.setPreset({warn:value})}
                            PlainLabel {text:"ask at"} UiSpinBox {objectName:"riskPresetHold";from:6;to:99;enabled:dialog.levelsEditable;value:dialog.preset?dialog.preset.hold:70;onValueModified:dialog.setPreset({hold:value})}
                            PlainLabel {text:"lock at"} UiSpinBox {objectName:"riskPresetLock";from:7;to:100;enabled:dialog.levelsEditable;value:dialog.preset?dialog.preset.lock:90;onValueModified:dialog.setPreset({lock:value})}
                        }
                        RowLayout {spacing:8
                            PlainLabel {text:"The meter halves every"}
                            UiSpinBox {objectName:"riskPresetHalfLife";from:1;to:1440;enabled:dialog.levelsEditable;value:dialog.preset?Math.round(dialog.preset.half_life_seconds/60):5;onValueModified:dialog.setPreset({half_life_seconds:value*60})}
                            PlainLabel {text:"minutes"}
                        }
                        PlainLabel {text:"How much each kind of command counts";font.bold:true;Layout.topMargin:6}
                        Note {text:"100% counts a line as it scores. Below 100% lowers it by at most "+(dialog.view.limits.most_lowered || 25)+" points, and never a line at "+(dialog.view.limits.never_lowered || 90)+"% or more, nor steps that chain across lines. A line doing several kinds counts as the heaviest."}
                        GridLayout {
                            columns:2;columnSpacing:16;rowSpacing:2;Layout.fillWidth:true
                            Repeater {model:dialog.view.areas || []
                                RowLayout {
                                    required property var modelData
                                    // Equal columns, and a long kind's name wraps rather than being cut off.
                                    Layout.fillWidth:true;Layout.preferredWidth:1
                                    PlainLabel {Layout.fillWidth:true;Layout.preferredWidth:1;wrapMode:Text.WordWrap;text:modelData.label}
                                    UiSpinBox {
                                        objectName:"riskWeight_"+modelData.id
                                        from:dialog.view.limits.least_weight || 50;to:dialog.view.limits.most_weight || 150;stepSize:5
                                        enabled:dialog.editable
                                        value:dialog.preset && dialog.preset.weights && dialog.preset.weights[modelData.id]!==undefined ? dialog.preset.weights[modelData.id] : 100
                                        textFromValue:function(v){return v+"%"}
                                        valueFromText:function(t){return parseInt(t)}
                                        onValueModified:dialog.setWeight(modelData.id,value)
                                    }
                                }
                            }
                        }
                        RowLayout {Layout.topMargin:6
                            UiButton {objectName:"riskPresetDefault";text:"Use for every session";enabled:!!dialog.preset && dialog.preset.id!==dialog.work.preset;onClicked:dialog.useEverywhere()}
                            Note {text:dialog.preset && dialog.preset.based_on?"Copied from "+dialog.presetName(dialog.preset.based_on)+".":""}
                        }
                    }
                }
            }
            // Which preset a folder or a saved session uses.
            ColumnLayout {
                spacing:6
                Note {text:"A session's own choice comes first, then the deepest folder holding it, then the preset for every session: "+dialog.presetName(dialog.work.preset || "standard")+"."}
                ListView {
                    id:assignedView;objectName:"riskAssignments"
                    Layout.fillWidth:true;Layout.fillHeight:true;clip:true;spacing:2
                    model:dialog.work.assignments || []
                    PlainLabel {visible:assignedView.count===0;text:"No folder or session has a preset of its own.";color:AppStyle.Theme.color("#9aa2a6")}
                    delegate:RowLayout {
                        required property var modelData;required property int index
                        width:assignedView.width
                        PlainLabel {Layout.fillWidth:true;elide:Text.ElideRight;text:dialog.placeLabel(modelData)+"  →  "+dialog.presetName(modelData.preset)}
                        IconButton {symbol:"delete";text:"Remove";onClicked:dialog.unassign(index)}
                    }
                }
                RowLayout {Layout.fillWidth:true
                    UiComboBox {id:assignKind;objectName:"riskAssignKind";model:["Folder","Session"];Layout.preferredWidth:110}
                    UiComboBox {id:assignTarget;objectName:"riskAssignTarget";Layout.fillWidth:true
                        model:assignKind.currentIndex===0 ? dialog.places.folders : dialog.places.sessions.map(s=>s.name+(s.folder?" ("+s.folder+")":""))}
                    UiComboBox {id:assignPreset;objectName:"riskAssignPreset";Layout.preferredWidth:200;model:dialog.presetList.map(p=>p.name)}
                    UiButton {objectName:"riskAssignAdd";text:"Choose";enabled:assignTarget.count>0
                        onClicked:{
                            const kind=assignKind.currentIndex===0?"folder":"session"
                            const target=kind==="folder"?dialog.places.folders[assignTarget.currentIndex]:(dialog.places.sessions[assignTarget.currentIndex] || {}).id
                            const p=dialog.presetList[assignPreset.currentIndex]
                            if(p)dialog.assign(kind,target,p.id)
                        }}
                }
            }
            // The person's own reviewer.
            ScrollView {
                clip:true;contentWidth:availableWidth
                ColumnLayout {
                    width:parent.width;spacing:6
                    Note {text:"An AI you run, asked about each command an agent sends, beside LinXTerm's own meter. The higher of the two scores counts, and its reason shows in the meter. While it thinks, the command waits as it does for your approval. If it fails, does not answer in time or answers in another form, LinXTerm's meter decides alone and says so."}
                    RowLayout {Layout.fillWidth:true
                        PlainLabel {text:"Reviewer"}
                        UiComboBox {id:kindChoice;objectName:"riskReviewerKind";Layout.fillWidth:true
                            model:["None","A model server with the OpenAI-style API (Ollama, LiteLLM, LM Studio…)","A model server with Ollama's own API","A program, such as an agent's command line"]
                            onCurrentIndexChanged:dialog.reviewerEdited()}
                    }
                    GridLayout {
                        visible:kindChoice.currentIndex===1 || kindChoice.currentIndex===2
                        columns:2;columnSpacing:8;Layout.fillWidth:true
                        PlainLabel {text:"Address"}
                        UiTextField {id:addressField;objectName:"riskReviewerAddress";Layout.fillWidth:true;placeholderText:"http://localhost:11434";onTextChanged:dialog.reviewerEdited()}
                        PlainLabel {text:"Model"}
                        UiTextField {id:modelField;objectName:"riskReviewerModel";Layout.fillWidth:true;placeholderText:"qwen3:8b";onTextChanged:dialog.reviewerEdited()}
                        UiCheckBox {id:keyBox;objectName:"riskReviewerNeedsKey";text:"Needs a key";Layout.columnSpan:2;onCheckedChanged:dialog.reviewerEdited()}
                        PlainLabel {visible:keyBox.checked;text:"Key"}
                        RowLayout {visible:keyBox.checked;Layout.fillWidth:true
                            UiTextField {id:keyField;objectName:"riskReviewerKey";Layout.fillWidth:true;echoMode:TextInput.Password;placeholderText:dialog.view.key_saved?"A key is saved in the system vault":"Paste the key"}
                            UiButton {text:"Save key";enabled:keyField.text.length>0;onClicked:dialog.saveKey()}
                            UiButton {text:"Forget key";enabled:dialog.view.key_saved===true;onClicked:dialog.forgetKey()}
                        }
                        Note {Layout.columnSpan:2;text:"Plain http:// goes only to this computer or an address on your own network; use https:// elsewhere. The key is kept in the system vault, never in LinXTerm's files."}
                    }
                    GridLayout {
                        visible:kindChoice.currentIndex===3
                        columns:2;columnSpacing:8;Layout.fillWidth:true
                        PlainLabel {text:"Program"}
                        UiTextField {id:programField;objectName:"riskReviewerProgram";Layout.fillWidth:true;placeholderText:"codex";onTextChanged:dialog.reviewerEdited()}
                        PlainLabel {text:"Arguments";Layout.alignment:Qt.AlignTop}
                        TextArea {id:argumentsField;objectName:"riskReviewerArguments";Layout.fillWidth:true;Layout.preferredHeight:70;placeholderText:"One per line, such as:\nexec\n{prompt}";selectByMouse:true;onTextChanged:dialog.reviewerEdited()
                            background:Rectangle {color:parent.palette.base;radius:2;border.width:1;border.color:parent.palette.mid}}
                        Note {Layout.columnSpan:2;text:"It runs with these arguments as they are, never through a shell. An argument that is exactly {prompt} receives the question; otherwise the question goes to its input. It must print one line of JSON with a score and a reason."}
                    }
                    RowLayout {visible:kindChoice.currentIndex>0
                        PlainLabel {text:"Wait at most"} UiSpinBox {id:timeoutBox;objectName:"riskReviewerTimeout";from:3;to:120;onValueChanged:dialog.reviewerEdited()} PlainLabel {text:"seconds for an answer"}
                    }
                    Rectangle {
                        visible:kindChoice.currentIndex>0 && dialog.outside()
                        Layout.fillWidth:true;implicitHeight:outsideColumn.implicitHeight+12;radius:3;color:AppStyle.Theme.color("#3a2a20")
                        ColumnLayout {id:outsideColumn;anchors.fill:parent;anchors.margins:6
                            PlainLabel {Layout.fillWidth:true;wrapMode:Text.WordWrap;color:AppStyle.Theme.color("#f0c090")
                                text:kindChoice.currentIndex===3?"A program can send what it is given anywhere, such as to an AI service on the internet.":"This server is not on this computer."}
                            UiCheckBox {id:agreeBox;objectName:"riskReviewerAgree";text:"I agree that each command, its tab, the agent's recent commands, my guide and recent terminal output go to this reviewer";onCheckedChanged:dialog.reviewerEdited()}
                        }
                    }
                    PlainLabel {visible:kindChoice.currentIndex>0;text:"The question it is asked";font.bold:true}
                    Note {visible:kindChoice.currentIndex>0;text:"Parts in braces are filled in: {command}, {tab}, {host}, {recent}, {preset}, {guide}, {builtin} and {output}. The output is put between markers saying it is untrusted, so a server cannot talk the reviewer into a low score."}
                    TextArea {id:promptField;objectName:"riskReviewerPrompt";visible:kindChoice.currentIndex>0;Layout.fillWidth:true;Layout.preferredHeight:180;wrapMode:TextEdit.Wrap;selectByMouse:true;textFormat:TextEdit.PlainText;onTextChanged:dialog.reviewerEdited()
                        background:Rectangle {color:parent.palette.base;radius:2;border.width:1;border.color:parent.palette.mid}}
                    RowLayout {visible:kindChoice.currentIndex>0
                        UiButton {text:"Use LinXTerm's question";onClicked:promptField.text=dialog.view.default_prompt || ""}
                        UiButton {objectName:"riskReviewerTest";text:dialog.testing?"Testing…":"Test the reviewer";enabled:!dialog.testing;onClicked:dialog.testReviewer()}
                    }
                    Note {visible:kindChoice.currentIndex>0;text:"The test asks it about two harmless and three risky sample lines. Nothing is run."}
                    Repeater {
                        model:dialog.testResult && dialog.testResult.results ? dialog.testResult.results : []
                        PlainLabel {
                            required property var modelData
                            objectName:"riskReviewerTestLine"
                            Layout.fillWidth:true;wrapMode:Text.WordWrap
                            color:AppStyle.Theme.color(modelData.good?"#9fd6a8":"#f5a0a0")
                            text:(modelData.good?"✓ ":"✗ ")+modelData.line+" — "+(modelData.error?modelData.error:Math.round(modelData.score)+"%: "+modelData.reason)+" ("+modelData.seconds+" s; expected "+(modelData.risky?"high":"low")+")"
                        }
                    }
                    PlainLabel {visible:!!dialog.testResult && dialog.testResult.passed!==undefined;font.bold:true
                        text:dialog.testResult?(dialog.testResult.passed+" of "+dialog.testResult.of+" answers as expected."):""}
                }
            }
        }
        PlainLabel {visible:dialog.problem.length>0;objectName:"riskSettingsProblem";Layout.fillWidth:true;wrapMode:Text.WordWrap;color:AppStyle.Theme.color("#f5a0a0");text:dialog.problem}
        PlainLabel {visible:dialog.notice.length>0 && dialog.problem.length===0;Layout.fillWidth:true;wrapMode:Text.WordWrap;color:AppStyle.Theme.color("#9fd6a8");text:dialog.notice}
        RowLayout {
            Layout.fillWidth:true
            Item {Layout.fillWidth:true}
            UiButton {objectName:"riskSettingsSave";text:"Save";enabled:dialog.dirty;onClicked:dialog.save()}
            UiButton {text:"Close";onClicked:dialog.close()}
        }
    }
}
