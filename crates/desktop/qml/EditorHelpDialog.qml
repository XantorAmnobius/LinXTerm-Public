import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Controls as Controls
import QtQuick.Layouts
import app.linxterm
import LinXTerm.Style 1.0 as AppStyle

// Which AI helps in the editor: off until a person chooses one here and agrees to what it is sent.
UiDialog {
    id:dialog
    property var host
    property var view:({services:[],config:{},keys:[]})
    property string message:""
    property bool failed:false
    property bool loading:false
    property int job:0
    property string jobKind:""
    property var found:[]
    readonly property var service:view.services[choice.currentIndex-1] || null
    readonly property bool keyKept:!!service && view.keys.includes(service.id)
    readonly property bool outside:!!service && !/^https?:\/\/(localhost|127\.0\.0\.1|\[::1\])([:\/]|$)/.test(addressField.text.trim())
    readonly property string place:{const m=/^https?:\/\/([^\/:]+)/.exec(addressField.text.trim());return m?m[1]:"it"}
    parent:Controls.Overlay.overlay;modal:true;anchors.centerIn:parent;width:Math.min(620,parent.width-40);height:Math.min(implicitHeight,parent.height-40)
    title:"AI help in the editor";standardButtons:Dialog.NoButton;closePolicy:Popup.CloseOnEscape
    function call(action,payload){return JSON.parse(host.manager.action(action,JSON.stringify(payload || {})))}
    function say(ok,text){failed=!ok;message=text;return ok}
    function show(){
        const r=call("editor_help",{});if(r.ok)view=r.value
        message="";failed=false;job=0;found=[]
        if(!r.ok)say(false,r.error);else if(view.problem)say(false,view.problem)
        load(view.config);open()
    }
    function load(c){
        loading=true
        choice.currentIndex=c.kind==="off" || !c.kind?0:Math.max(0,view.services.findIndex(s=>s.id===c.service))+1
        addressField.text=c.address || "";modelField.editText=c.model || "";typeBox.checked=c.as_i_type===true
        timeoutBox.value=c.timeout_seconds || 60;agreeBox.checked=c.outside_agreed===true;keyField.text=""
        loading=false
    }
    function chosen(){
        found=[];message="";agreeBox.checked=false;keyField.text=""
        addressField.text=service?service.address:"";modelField.editText=""
        if(service && (!service.key || keyKept) && service.address.length)listModels()
    }
    function form(){
        if(!service)return Object.assign({},view.config,{kind:"off"})
        return {kind:service.kind,service:service.id,address:addressField.text.trim(),model:modelField.editText.trim(),key:service.key || keyKept || keyField.text.trim().length>0,
            timeout_seconds:timeoutBox.value,as_i_type:typeBox.checked,outside_agreed:agreeBox.checked}
    }
    function start(kind,action,payload){
        const r=call(action,payload);if(!r.ok)return say(false,r.error)
        job=r.value.job;jobKind=kind;failed=false;message=kind==="models"?"Asking for its models…":"Trying it…";return true
    }
    function listModels(){return start("models","editor_help_models",{config:form(),key:keyField.text.trim()})}
    function tryIt(){return start("try","editor_help_ask",{config:form(),key:keyField.text.trim(),place:{name:"add.py",language:"Python",before:"def add(a, b):\n    return ",after:"\n\nprint(add(1, 2))\n"}})}
    function save(){
        const r=call("editor_help_save",{config:form(),key:keyField.text.trim()})
        if(!r.ok)return say(false,r.error)
        host.loadHelp();close();return true
    }
    function forget(){const r=call("editor_help_forget",{service:service.id});if(r.ok){view=Object.assign({},view,{keys:view.keys.filter(k=>k!==service.id)});say(true,"The key was removed from the system vault.")}else say(false,r.error)}
    function poll(){
        const r=call("editor_help_take",{job:job});if(r.ok && r.value.waiting)return
        const kind=jobKind;job=0
        if(!r.ok){say(false,r.error);return}
        if(kind==="models"){
            const typed=modelField.editText;found=r.value.answer;modelField.editText=typed
            say(true,found.length?found.length+(found.length===1?" model.":" models. Choose one."):"It has no models yet.")
            if(!typed.length && found.length===1)modelField.editText=found[0]
        }else say(r.value.answer.length>0,r.value.answer.length?"It works. For \u201creturn \u201d it offered: "+r.value.answer.split("\n")[0]:"It answered, but offered nothing for a small Python function. Another model may do better.")
    }
    onClosed:job=0
    Timer {interval:120;repeat:true;running:dialog.job>0;onTriggered:dialog.poll()}
    component Note:UiLabel {Layout.fillWidth:true;wrapMode:Text.WordWrap;textFormat:Text.PlainText;font.pixelSize:AppStyle.Typography.px(11);color:AppStyle.Theme.color("#aaaaaa")}
    contentItem:ColumnLayout {
        spacing:AppStyle.Density.gap
        Note {text:"An AI model you choose completes at the cursor with Ctrl+Space, or changes what you have selected as you ask. It only offers text: you take it or leave it. Words of the file itself are offered with Ctrl+Space without any model."}
        GridLayout {
            columns:2;columnSpacing:8;rowSpacing:AppStyle.Density.gap;Layout.fillWidth:true
            UiLabel {text:"Service"}
            UiComboBox {id:choice;objectName:"EditorHelpService";Layout.fillWidth:true;model:["Off"].concat(dialog.view.services.map(s=>s.name));onActivated:dialog.chosen();Accessible.name:"Service"}
            UiLabel {text:"Address";visible:!!dialog.service}
            UiTextField {id:addressField;objectName:"EditorHelpAddress";visible:!!dialog.service;Layout.fillWidth:true;placeholderText:"https://models.example.com/v1";Accessible.name:"Address"}
            UiLabel {text:"Key";visible:!!dialog.service}
            RowLayout {
                visible:!!dialog.service;Layout.fillWidth:true
                UiTextField {id:keyField;objectName:"EditorHelpKey";Layout.fillWidth:true;echoMode:TextInput.Password;placeholderText:dialog.keyKept?"A key is kept in the system vault":dialog.service && dialog.service.key?"Paste the key":"Only if the server asks for one";Accessible.name:"Key"}
                UiButton {visible:dialog.keyKept;text:"Forget key";onClicked:dialog.forget()}
            }
            UiLabel {text:"Model";visible:!!dialog.service}
            RowLayout {
                visible:!!dialog.service;Layout.fillWidth:true
                UiComboBox {id:modelField;objectName:"EditorHelpModel";Layout.fillWidth:true;editable:true;model:dialog.found;currentIndex:-1;Accessible.name:"Model"}
                IconButton {objectName:"EditorHelpModels";symbol:"refresh";text:"Get the list";enabled:!dialog.job;onClicked:dialog.listModels()}
            }
            UiLabel {text:"Wait at most";visible:!!dialog.service}
            RowLayout {visible:!!dialog.service;UiSpinBox {id:timeoutBox;from:3;to:300;Accessible.name:"Seconds to wait for an answer"} UiLabel {text:"seconds for an answer"}}
        }
        UiCheckBox {id:typeBox;objectName:"EditorHelpTyping";wrap:true;Layout.fillWidth:true;visible:!!dialog.service;text:"Also offer a completion when I pause while typing"}
        Rectangle {
            visible:dialog.outside;Layout.fillWidth:true;implicitHeight:outsideColumn.implicitHeight+12;radius:3;color:AppStyle.Theme.color("#3a2a20")
            ColumnLayout {
                id:outsideColumn;anchors.fill:parent;anchors.margins:6
                UiLabel {Layout.fillWidth:true;wrapMode:Text.WordWrap;textFormat:Text.PlainText;color:AppStyle.Theme.color("#f0c090");text:"This service is not on this computer. The part of the file around the cursor, what you select and what you ask go to "+dialog.place+". Files that look like they hold passwords or keys are never sent unless you say so for that file."}
                UiCheckBox {id:agreeBox;objectName:"EditorHelpAgree";wrap:true;Layout.fillWidth:true;text:"I agree to that"}
            }
        }
        Note {visible:!!dialog.service;text:"The key is kept in the system vault, never in LinXTerm's files. Code models, such as Qwen Coder, complete best."}
        UiLabel {objectName:"EditorHelpMessage";Layout.fillWidth:true;visible:text.length>0;wrapMode:Text.Wrap;textFormat:Text.PlainText;text:dialog.message;color:dialog.failed?AppStyle.Theme.color("#e4b16b"):AppStyle.Theme.color("#9fd6a8")}
        RowLayout {
            Layout.alignment:Qt.AlignHCenter;spacing:AppStyle.Density.gap
            IconButton {objectName:"EditorHelpTry";visible:!!dialog.service;symbol:"play";text:"Try it";enabled:!dialog.job;onClicked:dialog.tryIt()}
            IconButton {objectName:"EditorHelpSave";symbol:"save";text:"Save";onClicked:dialog.save()}
            IconButton {symbol:"cancel";text:"Cancel";onClicked:dialog.close()}
        }
    }
}
