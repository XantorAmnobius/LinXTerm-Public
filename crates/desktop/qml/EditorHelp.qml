import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Controls as Controls
import QtQuick.Layouts
import app.linxterm
import LinXTerm.Style 1.0 as AppStyle

// What helps while typing in one file: words of the file and its language, and, once a person
// chose a model, its completion, in a small panel at the cursor. It sits in the text, so it scrolls with it.
// It never changes the text by itself: Tab takes what is marked.
Item {
    id:help
    /// The document (EditorDocument), and its text area.
    required property var editor
    required property var area
    /// The part of the text that shows, for the panel to stay in.
    property rect view:Qt.rect(0,0,area.width,area.height)
    readonly property var chosen:editor.host && editor.host.help?editor.host.help:({active:false,label:"",outside:false,as_i_type:false})
    readonly property bool usable:editor.loaded && !editor.protectedText && !area.readOnly
    property bool open:false
    /// Asked for with Ctrl+Space, rather than after a pause in typing: Enter and the arrows are the panel's too.
    property bool byHand:false
    property string begun:""
    property var words:[]
    property string answer:""
    property string note:""
    property int job:0
    property int marked:0
    /// Where in the text the offer belongs.
    property int at:0
    /// The person said yes to sending this file, though it looks like it holds secrets.
    property bool allowed:false
    /// Why this file is not sent, as it was last looked at.
    property string refusal:""
    readonly property int entries:words.length+(answer.length?1:0)
    readonly property bool markedAnswer:answer.length>0 && marked===words.length
    function call(action,payload){return JSON.parse(editor.manager.action(action,JSON.stringify(payload || {})))}
    function close(){if(job){call("editor_help_drop",{job:job});job=0}open=false;answer="";words=[];note=""}
    function place(asked){
        const from=area.selectionStart,to=area.selectionEnd
        return {name:editor.fileName,language:editor.language.length?editor.languageName(editor.language):"",
            before:area.getText(Math.max(0,from-8000),from),after:area.getText(to,Math.min(area.length,to+3000)),selected:asked?area.getText(from,to):"",asked:asked || ""}
    }
    /// Whether this file may go to the model, asking the person when it looks like one that should not.
    function mayAsk(then){
        if(!chosen.outside || allowed)return true
        // Each time, as a key may have been typed or pasted since.
        const r=call("editor_help_secret_file",{name:editor.fileName,text:area.getText(0,Math.min(area.length,200000))});refusal=r.ok && r.value?r.value:""
        if(!refusal.length)return true
        if(then){consent.then=then;consent.open()}
        return false
    }
    function findWords(){
        const r=call("editor_help_words",{before:area.getText(Math.max(0,area.cursorPosition-200000),area.cursorPosition),after:area.getText(area.cursorPosition,Math.min(area.length,area.cursorPosition+200000)),language:editor.language})
        begun=r.ok?r.value.begun:"";words=r.ok?r.value.words:[]
    }
    /// Offers what there is at the cursor. `hand`: the person asked for it now.
    function offer(hand){
        if(!usable || area.selectionStart!==area.selectionEnd)return false
        close();byHand=hand;at=area.cursorPosition;marked=0
        if(hand)findWords();else{words=[];begun=""}
        if(chosen.active && (hand?mayAsk(function(){help.offer(true)}):mayAsk(null))){
            const r=call("editor_help_ask",{place:place(""),allowed:allowed})
            if(r.ok)job=r.value.job;else if(hand)note=r.error
        }
        if(hand && !words.length && !job && !note.length)note=chosen.active?"":"No word here to complete. AI help is off: AI\u2026 below the text sets it up."
        open=hand && (words.length>0 || job>0 || note.length>0)
        return open || job>0
    }
    function take(){
        if(!open || !entries)return false
        const from=markedAnswer?area.cursorPosition:area.cursorPosition-begun.length,text=markedAnswer?answer:words[marked]
        close();editor.put(from,area.cursorPosition,text,from+text.length);return true
    }
    function takeAnswer(r){
        job=0
        if(!r.ok){note=r.error;open=byHand && (words.length>0 || note.length>0);return}
        answer=r.value.answer
        if(!answer.length){if(byHand && !words.length)note="Nothing to add here.";open=byHand && (words.length>0 || note.length>0);return}
        note="";open=true
        if(!words.length)marked=0
    }
    function poll(){const r=call("editor_help_take",{job:job});if(r.ok && r.value.waiting)return;takeAnswer(r)}
    /// A key for the panel, before the editor's own handling: whether it was one of these.
    function keyed(key,modifiers){
        if(key===Qt.Key_Space && (modifiers & Qt.ControlModifier)){offer(true);return true}
        if(!open)return false
        if(key===Qt.Key_Escape){close();return true}
        if(modifiers & (Qt.ControlModifier|Qt.AltModifier|Qt.MetaModifier))return false
        if(key===Qt.Key_Tab && !(modifiers & Qt.ShiftModifier) && entries)return take()
        if(!byHand)return false
        if((key===Qt.Key_Return || key===Qt.Key_Enter) && entries)return take()
        if(key===Qt.Key_Down && entries>1){marked=(marked+1)%entries;return true}
        if(key===Qt.Key_Up && entries>1){marked=(marked+entries-1)%entries;return true}
        return false
    }
    /// The text changed under the offer, or the cursor went elsewhere.
    function moved(){
        const now=area.cursorPosition
        if(now===at)return
        if(open || job){
            const typed=now>at?area.getText(at,now):""
            // Typing on into what is offered keeps it; anything else ends it.
            if(answer.length && typed.length && answer.startsWith(typed) && answer.length>typed.length){
                answer=answer.slice(typed.length);at=now;if(byHand){const m=markedAnswer;findWords();marked=m?words.length:0}return
            }
            const wasWord=byHand && words.length>0 && typed.length>0 && /^\w+$/.test(typed)
            close()
            if(wasWord){at=now;byHand=true;marked=0;findWords();open=words.length>0;return}
        }
        at=now
    }
    function typed(){if(chosen.active && chosen.as_i_type && usable)pause.restart()}
    Timer {id:pause;interval:700;onTriggered:{const c=help.area.cursorPosition,next=help.area.getText(c,c+1);if(!help.open && help.area.activeFocus && c>0 && (next==="" || /[\s)\]}"'`;,]/.test(next)))help.offer(false)}}
    Timer {interval:60;repeat:true;running:help.job>0;onTriggered:help.poll()}
    Connections {
        target:help.area
        function onCursorPositionChanged(){Qt.callLater(help.moved)}
        function onActiveFocusChanged(){if(!help.area.activeFocus){pause.stop();help.close()}}
        function onTextChanged(){if(!help.editor.loading)help.typed()}
    }
    Rectangle {
        id:panel;objectName:"EditorHelpPanel"
        visible:help.open;z:50
        readonly property rect cursor:help.open?help.area.cursorRectangle:Qt.rect(0,0,0,0)
        readonly property real below:cursor.y+cursor.height+3
        x:Math.max(help.view.x+4,Math.min(cursor.x,help.view.x+help.view.width-width-20))
        y:below+height>help.view.y+help.view.height && cursor.y-height-3>=help.view.y?cursor.y-height-3:below
        width:Math.min(560,Math.max(260,column.implicitWidth+12));height:column.implicitHeight+8
        color:AppStyle.Theme.color("#20262b");border.color:AppStyle.Theme.edgeOf("menuEdge",AppStyle.Theme.color("#606060"));radius:AppStyle.Theme.radius("menu",3)
        MouseArea {anchors.fill:parent;acceptedButtons:Qt.AllButtons;onWheel:function(wheel){wheel.accepted=true}}
        ColumnLayout {
            id:column;anchors.fill:parent;anchors.margins:4;spacing:0
            Repeater {
                model:help.words
                Rectangle {
                    required property string modelData
                    required property int index
                    Layout.fillWidth:true;implicitWidth:word.implicitWidth+12;implicitHeight:word.implicitHeight+4;radius:2
                    color:help.marked===index?AppStyle.Theme.color("#42637a"):"transparent"
                    Text {id:word;x:6;y:2;text:parent.modelData;textFormat:Text.PlainText;font:help.area.font;color:help.marked===parent.index?AppStyle.Theme.color("#ffffff"):AppStyle.Theme.color("#dedede")}
                    MouseArea {anchors.fill:parent;onClicked:{help.marked=parent.index;help.take()}}
                    Accessible.role:Accessible.ListItem;Accessible.name:modelData
                }
            }
            Rectangle {
                objectName:"EditorHelpAnswer";visible:help.answer.length>0;Layout.fillWidth:true;implicitWidth:Math.min(540,answerText.implicitWidth+12);implicitHeight:answerText.implicitHeight+6;radius:2
                color:help.markedAnswer && help.words.length?AppStyle.Theme.color("#42637a"):"transparent"
                Text {
                    id:answerText;x:6;y:3;width:parent.width-12;textFormat:Text.PlainText;font:help.area.font;elide:Text.ElideRight;maximumLineCount:12
                    color:AppStyle.Theme.color("#a6d8f0");text:help.answer
                }
                MouseArea {anchors.fill:parent;onClicked:{help.marked=help.words.length;help.take()}}
                Accessible.role:Accessible.ListItem;Accessible.name:help.answer
            }
            UiLabel {
                Layout.fillWidth:true;Layout.margins:3;wrapMode:Text.Wrap;textFormat:Text.PlainText;font.pixelSize:AppStyle.Typography.px(11)
                visible:text.length>0;color:help.note.length?AppStyle.Theme.color("#e4b16b"):AppStyle.Theme.color("#aaaaaa")
                text:help.note.length?help.note:help.job?"Asking "+help.chosen.label+"\u2026":(help.answer.split("\n").length>12?help.answer.split("\n").length+" lines. ":"")+"Tab takes it, Esc leaves it"
            }
        }
    }
    component Shown:ScrollView {
        property alias text:shownArea.text
        Layout.fillWidth:true;Layout.fillHeight:true;clip:true
        TextArea {id:shownArea;readOnly:true;selectByMouse:true;textFormat:TextEdit.PlainText;wrapMode:TextEdit.NoWrap;font:help.area.font;color:AppStyle.Theme.color("#dedede");background:Rectangle {color:AppStyle.Theme.color("#151515")}}
    }
    // ---- A change asked for in words, shown before it is put into the text.
    function askForChange(){
        if(!usable)return
        if(!chosen.active){editor.host.setUpHelp();return}
        if(!mayAsk(function(){help.askForChange()}))return
        close();change.from=area.selectionStart;change.to=area.selectionEnd;change.was=area.getText(change.from,change.to);change.now="";change.problem="";change.open();askField.forceActiveFocus()
    }
    UiDialog {
        id:consent;property var then:null
        parent:Controls.Overlay.overlay;anchors.centerIn:parent;modal:true;width:Math.min(480,parent.width-40);height:Math.min(implicitHeight,parent.height-40);title:"Send parts of this file?";standardButtons:Dialog.Yes|Dialog.No
        contentItem:ColumnLayout {UiLabel {Layout.fillWidth:true;wrapMode:Text.WordWrap;textFormat:Text.PlainText;text:"AI help would send parts of "+help.editor.safe(help.editor.fileName)+" to "+help.chosen.label+", but "+help.refusal+". Send them anyway, for this file until it is closed?"}}
        onAccepted:{help.allowed=true;if(then)then();then=null}
    }
    UiDialog {
        id:change;objectName:"EditorHelpChange"
        property int from:0
        property int to:0
        property string was:""
        property string now:""
        property string problem:""
        property int asking:0
        function ask(){
            if(asking || !askField.text.trim().length)return
            const p=help.place(askField.text.trim());p.selected=was
            const r=help.call("editor_help_ask",{place:p,allowed:help.allowed});problem=r.ok?"":r.error;now="";if(r.ok)asking=r.value.job
        }
        function poll(){
            const r=help.call("editor_help_take",{job:asking});if(r.ok && r.value.waiting)return
            asking=0;if(!r.ok)problem=r.error;else if(!r.value.answer.length)problem="It gave nothing back.";else now=r.value.answer
        }
        function putIn(){
            // What it answers belongs to the text as it was asked about.
            if(help.area.getText(from,to)!==was){problem="The text changed meanwhile. Ask again.";return}
            const text=now;close();help.editor.put(from,to,text,from+text.length);help.area.forceActiveFocus()
        }
        parent:Controls.Overlay.overlay;anchors.centerIn:parent;modal:true;width:Math.min(860,parent.width-40);height:Math.min(600,parent.height-40)
        title:was.length?"Ask AI to change the selected text":"Ask AI to write text here";standardButtons:Dialog.NoButton;closePolicy:Popup.CloseOnEscape
        onClosed:{if(asking){help.call("editor_help_drop",{job:asking});asking=0}now=""}
        Timer {interval:80;repeat:true;running:change.asking>0;onTriggered:change.poll()}
        contentItem:ColumnLayout {
            spacing:AppStyle.Density.gap
            RowLayout {
                spacing:AppStyle.Density.gap
                UiTextField {id:askField;objectName:"EditorHelpAsked";Layout.fillWidth:true;placeholderText:change.was.length?"What should change, such as: check every argument first":"What to write, such as: a function that reads the settings file";onAccepted:change.ask();Accessible.name:"What to do"}
                IconButton {objectName:"EditorHelpAsk";symbol:"accept";text:change.now.length?"Ask again":"Ask";enabled:!change.asking && askField.text.trim().length>0;onClicked:change.ask()}
            }
            RowLayout {
                Layout.fillWidth:true;Layout.fillHeight:true;spacing:AppStyle.Density.gap
                ColumnLayout {visible:change.was.length>0;Layout.fillWidth:true;Layout.preferredWidth:1;UiLabel {text:"Now"} Shown {text:change.was}}
                ColumnLayout {Layout.fillWidth:true;Layout.preferredWidth:1;UiLabel {text:change.was.length?"Instead":"To put in"} Shown {objectName:"EditorHelpInstead";text:change.now}}
            }
            UiLabel {Layout.fillWidth:true;wrapMode:Text.Wrap;textFormat:Text.PlainText;color:change.problem.length?AppStyle.Theme.color("#e4b16b"):AppStyle.Theme.color("#aaaaaa")
                text:change.problem.length?change.problem:change.asking?"Asking "+help.chosen.label+"\u2026":change.now.length?"Read it before you put it in. Undo takes it back.":"Asks "+help.chosen.label+(help.chosen.outside?", outside this computer.":".")}
            RowLayout {
                Layout.alignment:Qt.AlignHCenter;spacing:AppStyle.Density.gap
                IconButton {objectName:"EditorHelpPutIn";symbol:"insert-below";text:"Put it in";enabled:change.now.length>0;onClicked:change.putIn()}
                IconButton {symbol:"cancel";text:"Cancel";onClicked:change.close()}
            }
        }
    }
}
