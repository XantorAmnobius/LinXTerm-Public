import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Controls as Controls
import QtQuick.Layouts
import QtQuick.Dialogs as NativeDialogs
import app.linxterm
import LinXTerm.Style 1.0 as AppStyle
import LinXTerm.Text 1.0

// One remote text file on its tab's existing SFTP owner, as a tab of the editor window. Saving and
// conflict rules live in the core; this only holds the text and shows the outcome.
Item {
    id:editor
    /// The editor window holding this, for raising it when something needs an answer.
    property var host:null
    /// Whether this is the tab shown, which its keyboard shortcuts follow.
    property bool current:false
    signal activateRequested()
    required property var manager
    required property string target
    required property string requestedPath
    /// Where the file comes from, as its tab shows it: the session's name, or This computer.
    property string source:""
    property string path:requestedPath
    property string version:""
    property string lineEnding:"lf"
    property bool bom:false
    property string encoding:"utf-8"
    property bool guessedEncoding:false
    /// How the file was read, which saving keeps unless another encoding is chosen.
    property string readEncoding:"utf-8"
    property bool mixedEndings:false
    property bool loaded:false
    property bool protectedText:false
    property bool dirty:false
    /// The text as it was opened or last saved.
    property string unchangedText:""
    property bool loading:false
    property string message:"Opening…"
    property bool failed:false
    property int pendingJob:0
    property string pendingKind:""
    property var pendingOperation:null
    property int attempts:0
    property string savedText:""
    property bool forceSave:false
    property bool closeAfterSave:false
    property bool discard:false
    /// Whether it was saved since it was opened, which names the older side of a comparison.
    property bool wasSaved:false
    property int line:1
    property int column:1
    readonly property bool busy:pendingKind.length>0
    readonly property string fileName:path.split("/").pop()
    readonly property string content:area.text
    readonly property bool canUndo:area.canUndo
    // The first five are the ones worked out when a file opens; the rest are only ever chosen.
    readonly property var encodings:[{id:"utf-8",name:"UTF-8"},{id:"utf-16le",name:"UTF-16 LE"},{id:"utf-16be",name:"UTF-16 BE"},{id:"windows-1252",name:"Windows-1252"},{id:"iso-8859-1",name:"ISO-8859-1"},
        {id:"shift_jis",name:"Shift_JIS"},{id:"euc-jp",name:"EUC-JP"},{id:"gb18030",name:"gb18030"},{id:"gbk",name:"GBK"},{id:"big5",name:"Big5"},{id:"euc-kr",name:"EUC-KR"},
        {id:"koi8-r",name:"KOI8-R"},{id:"koi8-u",name:"KOI8-U"},{id:"ibm866",name:"IBM866"},
        {id:"windows-1250",name:"windows-1250"},{id:"windows-1251",name:"windows-1251"},{id:"windows-1253",name:"windows-1253"},{id:"windows-1254",name:"windows-1254"},{id:"windows-1255",name:"windows-1255"},{id:"windows-1256",name:"windows-1256"},{id:"windows-1257",name:"windows-1257"},{id:"windows-1258",name:"windows-1258"},{id:"windows-874",name:"windows-874"},
        {id:"iso-8859-2",name:"ISO-8859-2"},{id:"iso-8859-3",name:"ISO-8859-3"},{id:"iso-8859-4",name:"ISO-8859-4"},{id:"iso-8859-5",name:"ISO-8859-5"},{id:"iso-8859-6",name:"ISO-8859-6"},{id:"iso-8859-7",name:"ISO-8859-7"},{id:"iso-8859-8",name:"ISO-8859-8"},{id:"iso-8859-10",name:"ISO-8859-10"},{id:"iso-8859-13",name:"ISO-8859-13"},{id:"iso-8859-14",name:"ISO-8859-14"},{id:"iso-8859-15",name:"ISO-8859-15"},{id:"iso-8859-16",name:"ISO-8859-16"},
        {id:"macintosh",name:"macintosh"}]
    function encodingName(id){const found=encodings.find(e=>e.id===id);return found?found.name:id}
    /// The languages the window knows (editor_languages.rs), and the one this file is: found by its name or
    /// first line, or chosen; "plain" for none.
    readonly property var languages:host && host.languages?host.languages:({languages:[],colours:{},auto_indent:true})
    onLanguagesChanged:if(loaded)findLanguage()
    property string foundLanguage:""
    property string chosenLanguage:""
    readonly property string language:chosenLanguage==="plain"?"":chosenLanguage || foundLanguage
    readonly property var definition:languages.languages.find(l=>l.id===language) || ({})
    readonly property var languageChoices:[{id:"",name:"Automatic: "+languageName(foundLanguage)},{id:"plain",name:"Plain text"}].concat(languages.languages.map(l=>({id:l.id,name:l.name})).sort((a,b)=>a.name.localeCompare(b.name)))
    function languageName(id){const l=languages.languages.find(l=>l.id===id);return l?l.name:"plain text"}
    function findLanguage(){
        const text=area.text,first=text.slice(0,400).split("\n")[0]
        const r=JSON.parse(manager.action("editor_language_of",JSON.stringify({name:fileName,first:first})))
        let found=r.ok?r.value:""
        if(!found && /^[{[]/.test(first) && text.length<1048576){try{JSON.parse(text);found="json"}catch(e){}}
        foundLanguage=found
    }
    // ---- Indenting: Enter goes on where the line did, Tab and Shift+Tab move lines by a step. The step is the
    // file's own if it has one, or else its language's.
    property string fileStep:""
    readonly property int stepSize:definition.indent && definition.indent.size?definition.indent.size:4
    readonly property string step:fileStep || (!definition.indent || definition.indent.tabs?"\t":" ".repeat(stepSize))
    function stepOf(text){
        const seen={};let tabs=0,spaces=0,before=0
        for(const line of text.slice(0,200000).split("\n")){
            if(!line.trim().length)continue
            if(line[0]==="\t"){tabs++;continue}
            const n=/^ */.exec(line)[0].length,by=Math.abs(n-before);before=n
            if(n>0)spaces++
            if(by>=2 && by<=8)seen[by]=(seen[by]||0)+1
        }
        if(tabs>spaces)return "\t"
        const most=Object.keys(seen).sort((a,b)=>seen[b]-seen[a])[0]
        return most?" ".repeat(Number(most)):""
    }
    function lineStart(at){
        const near=Math.max(0,at-4000),found=area.getText(near,at).lastIndexOf("\n")
        return found>=0?near+found+1:near===0?0:area.getText(0,at).lastIndexOf("\n")+1
    }
    function stepBack(lead){return lead.endsWith("\t")?lead.slice(0,-1):lead.slice(0,Math.max(0,lead.length-(step==="\t"?stepSize:step.length)))}
    function put(from,to,text,cursor){highlight.replace(from,to,text);area.cursorPosition=cursor}
    function newLine(){
        const from=area.selectionStart,to=area.selectionEnd,start=lineStart(from),before=area.getText(start,from)
        const lead=/^[ \t]*/.exec(before)[0],rules=definition.indent || {}
        // A line of nothing but its indent is left empty, as no one means the spaces.
        if(before.length && before===lead){put(area.getText(to,to+1)==="\n" || to===area.length?start:from,to,"\n"+lead,(area.getText(to,to+1)==="\n" || to===area.length?start:from)+1+lead.length);return true}
        if(highlight.finds(rules.more_after || "",before)){
            const closes={"{":"}","[":"]","(":")"}[before.trim().slice(-1)]
            const split=closes!==undefined && area.getText(to,to+1)===closes
            put(from,to,"\n"+lead+step+(split?"\n"+lead:""),from+1+lead.length+step.length);return true
        }
        const next=highlight.finds(rules.less_after || "",before)?stepBack(lead):lead
        put(from,to,"\n"+next,from+1+next.length);return true
    }
    function moveLines(back){
        const start=lineStart(area.selectionStart);let end=area.selectionEnd
        if(end>start && end>area.selectionStart && area.getText(end-1,end)==="\n")end--
        const whole=end+area.getText(end,Math.min(area.length,end+4000)).split("\n")[0].length
        const was=area.getText(start,whole),lines=was.split("\n")
        const now=lines.map(l=>back?(l[0]==="\t"?l.slice(1):l.replace(new RegExp("^ {1,"+(step==="\t"?stepSize:step.length)+"}"),"")):l.length?step+l:l)
        const text=now.join("\n");if(text===was)return false
        const at=area.cursorPosition,one=lines.length===1
        highlight.replace(start,whole,text)
        if(one)area.cursorPosition=Math.max(start,at+text.length-was.length);else area.select(start,start+text.length)
        return true
    }
    /// A key pressed in the text, before Qt's own handling: whether it was one of these.
    function keyed(key,modifiers,typed){
        if(area.readOnly || !languages.auto_indent)return false
        const alone=area.selectionStart===area.selectionEnd,at=area.cursorPosition
        if("}])".includes(typed) && typed.length===1){
            const start=lineStart(at),lead=area.getText(start,at),opens={"}":"{","]":"[",")":"("}[typed]
            if(!alone || !lead.length || lead.trim().length || !highlight.finds((definition.indent || {}).more_after || "",opens))return false
            const back=stepBack(lead);put(start,at,back+typed,start+back.length+1);return true
        }
        if(modifiers & (Qt.ControlModifier|Qt.AltModifier|Qt.MetaModifier))return false
        if(key===Qt.Key_Return || key===Qt.Key_Enter)return newLine()
        if(key===Qt.Key_Backtab || (key===Qt.Key_Tab && (modifiers & Qt.ShiftModifier)))return moveLines(true)
        if(key===Qt.Key_Tab){
            if(!alone && area.getText(area.selectionStart,area.selectionEnd).includes("\n"))return moveLines(false)
            const from=area.selectionStart,width=step.length,text=step==="\t"?step:" ".repeat(width-(from-lineStart(from))%width)
            put(from,area.selectionEnd,text,from+text.length);return true
        }
        if(key===Qt.Key_Backspace && alone && step!=="\t"){
            const lead=area.getText(lineStart(at),at)
            if(lead.length<2 || !/^ +$/.test(lead))return false
            const n=lead.length%step.length || step.length;put(at-n,at,"",at-n);return true
        }
        return false
    }
    readonly property alias comparison:compareView
    readonly property int tabColumns:definition.indent && definition.indent.tabs?stepSize:8
    /// Puts text in place of a part of this one, as one step to undo.
    function replaceText(from,to,text){highlight.replace(from,to,text);if(area.text===unchangedText)dirty=false}
    readonly property alias highlighter:highlight
    readonly property alias helper:help
    signal finished()
    readonly property string title:(dirty?"* ":"")+safe(fileName)+(source.length?" ("+safe(source)+")":"")+" - LinXTerm editor"
    readonly property string tabTitle:(dirty?"* ":"")+safe(fileName)
    /// The full path as people write it: this computer's Windows paths with their drive letter first.
    readonly property string shownPath:asWritten(path)
    function asWritten(path){const m=path.match(/^\/([A-Za-z]:)(\/.*)?$/);return safe(m?(m[1]+(m[2]||"/")).replace(/\//g,"\\"):path)}
    function safe(value){return value.replace(/[\u0000-\u001f\u007f]/g,c=>"\\x"+c.charCodeAt(0).toString(16).padStart(2,"0"))}
    function act(command,payload){return JSON.parse(manager.sftp_action(command,JSON.stringify(Object.assign({id:target},payload)),""))}
    function begin(kind,operation){pendingKind=kind;pendingOperation=operation;attempts=0;submitPending()}
    function submitPending(){
        const result=act("submit",{operation:pendingOperation})
        if(result.ok){pendingJob=result.job_id;pendingOperation=null;return}
        // Another job on this connection is brief or the user can cancel it; do not lose this request.
        if(String(result.error).startsWith("Wait for the current") && ++attempts<120){message="Waiting for the connection…";retry.restart();return}
        finish();report(result.error)
    }
    function finish(){pendingKind="";pendingJob=0;pendingOperation=null}
    function report(text){message=text;failed=true;stayOpen()}
    /// Not saved after all: this tab stays, and so does the window that was being closed with it.
    function stayOpen(){closeAfterSave=false;if(host)host.closingAll=false}
    function poll(){
        const status=act("status",{})
        if(!status.ok || status.phase==="not_connected" || status.phase==="disconnected" || status.phase==="error"){finish();report("The file connection ended. Your text is still here: reconnect SFTP on the tab and save again, or save a local copy.");return}
        // Each tab looks for its own job, as several on one connection can finish close together.
        const result=(status.recent_edits||[]).find(e=>e.job_id===pendingJob) || status.last_edit
        if(!result || result.job_id!==pendingJob || ["running","waiting"].includes(result.state))return
        const kind=pendingKind;finish()
        if(result.state!=="complete"){if(kind==="save" && result.edit && result.edit.conflict){conflictText.text=result.message;message="Not saved: the file changed on the server.";failed=true;conflictDialog.open();stayOpen()}else report(result.message);return}
        if(kind==="read")showText(result.job_id);else saved(result.edit)
    }
    function showText(job){
        const result=act("read_text",{job:job})
        act("release_text",{job:job})
        if(!result.ok){report(result.error);return}
        loading=true;area.text=result.text;loading=false;unchangedText=area.text
        path=result.path;version=result.version;lineEnding=result.line_ending;bom=result.bom;mixedEndings=result.mixed_line_endings
        encoding=result.encoding;readEncoding=result.encoding;guessedEncoding=result.guessed_encoding===true;encodingChoice.currentIndex=encodings.findIndex(e=>e.id===encoding)
        // The text widget normalizes some characters. Compare instead of guessing which, so
        // saving can never silently alter a line nobody touched.
        protectedText=area.text!==result.text
        findLanguage();fileStep=stepOf(area.text)
        dirty=false;wasSaved=false;loaded=true;failed=false;area.cursorPosition=0;area.forceActiveFocus()
        message=protectedText?"Read-only: this file has characters the editor cannot keep unchanged, such as non-breaking spaces or lone carriage returns. Download it to edit.":mixedEndings?"Mixed line endings: saving writes "+endingName()+" throughout.":guessedEncoding?"Not UTF-8, so opened as "+encodingName(encoding)+". If it looks wrong, reopen it as another encoding.":"Opened."
    }
    function endingName(){return lineEnding==="crlf"?"CRLF":"LF"}
    function saved(edit){
        version=edit.version;path=edit.path;forceSave=false;wasSaved=true
        dirty=area.text!==savedText;unchangedText=savedText;savedText="";failed=false;message="Saved."
        // Closed while an earlier save was still on its way: what was typed since is saved as well first.
        if(closeAfterSave && dirty){save(false);return}
        if(closeAfterSave){closeAfterSave=false;discard=true;close()}
    }
    function save(force){
        if(!loaded || protectedText || busy)return false
        forceSave=!!force;savedText=area.text;message="Saving…";failed=false
        begin("save",{op:"write_text",path:path,text:savedText,line_ending:lineEnding,bom:bom,encoding:encoding,version:version,force:forceSave})
        return true
    }
    function reload(){dirty=false;loaded=false;message="Opening…";failed=false;begin("read",{op:"read_text",path:path})}
    /// Reads the file again as this encoding. Edits are kept from being lost by asking first.
    function reopenAs(id){dirty=false;loaded=false;message="Opening as "+encodingName(id)+"…";failed=false;begin("read",{op:"read_text",path:path,encoding:id})}
    /// Saves in this encoding from now on. A byte order mark is kept for UTF-16, where it matters most.
    function saveAs(id){encoding=id;if(id.startsWith("utf-16"))bom=true;if(!id.startsWith("utf"))bom=false;if(id!==readEncoding)message="Saving will write "+encodingName(id)+"."}
    function resolveConflict(choice){conflictDialog.close();if(choice==="overwrite")save(true);else if(choice==="reload")reload()}
    function insert(position,text){area.insert(position,text)}
    function raiseUnsaved(){activateRequested();if(host){host.raise();host.requestActivate()}unsavedDialog.open()}
    function answerUnsaved(choice){
        unsavedDialog.close()
        // Cancel keeps everything open, so closing the window stops there.
        if(choice==="cancel")stayOpen()
        if(choice==="save"){closeAfterSave=true;save(false)}else if(choice==="discard"){discard=true;close()}
    }
    /// Closes this tab, asking first about unsaved text.
    function close(){if(dirty && !discard){raiseUnsaved();return}finished()}
    function focusText(){if(compareView.visible)compareView.takeFocus();else area.forceActiveFocus()}
    function find(backward){
        const needle=findField.text.toLowerCase();if(!needle.length)return false
        const hay=area.text.toLowerCase()
        const from=backward?area.selectionStart-1:area.selectionEnd
        let index=backward?(from<0?-1:hay.lastIndexOf(needle,from)):hay.indexOf(needle,from)
        if(index<0)index=backward?hay.lastIndexOf(needle):hay.indexOf(needle)
        if(index<0){message="Not found.";return false}
        area.select(index,index+needle.length);area.forceActiveFocus();message="Opened.";return true
    }
    function saveLocal(url){
        const body=(bom && encoding==="utf-8"?"﻿":"")+(lineEnding==="crlf"?area.text.replace(/\n/g,"\r\n"):area.text)
        const result=JSON.parse(manager.action("save_text",JSON.stringify({path:manager.local_file_path(url),text:body})))
        if(!result.ok)report(result.error);else{failed=false;message="Local copy saved"+(encoding==="utf-8"?"":" as UTF-8")+". The remote file was not changed."}
    }
    Component.onCompleted:begin("read",{op:"read_text",path:requestedPath})
    Timer {interval:80;repeat:true;running:editor.pendingJob>0;onTriggered:editor.poll()}
    Timer {id:retry;interval:250;onTriggered:editor.submitPending()}
    Timer {id:cursorRead;interval:120;onTriggered:{const before=area.getText(0,area.cursorPosition).split("\n");editor.line=before.length;editor.column=before[before.length-1].length+1}}
    Shortcut {enabled:editor.current;sequences:[StandardKey.Save];onActivated:editor.save(false)}
    Shortcut {enabled:editor.current;sequences:[StandardKey.Find];onActivated:{findField.forceActiveFocus();findField.selectAll()}}
    Shortcut {enabled:editor.current;sequence:"Ctrl+K";onActivated:help.askForChange()}
    Shortcut {enabled:editor.current;sequence:"F3";onActivated:editor.find(false)}
    Shortcut {enabled:editor.current;sequence:"Shift+F3";onActivated:editor.find(true)}
    ColumnLayout {
        anchors.fill:parent;spacing:0
        RowLayout {
            Layout.fillWidth:true;Layout.margins:4;spacing:4
            // On more than one line where the window or the font leaves no room for one.
            Flow {
            Layout.fillWidth:true;spacing:4
            IconButton {symbol:"save";text:"Save";enabled:editor.loaded && !editor.protectedText && !editor.busy;onClicked:editor.save(false)}
            IconButton {objectName:"EditorPreview";symbol:"view";text:"Preview changes";enabled:editor.loaded && !editor.protectedText && (editor.dirty || editor.encoding!==editor.readEncoding);onClicked:compareView.showSaved()
                ToolTip.visible:hovered;ToolTip.delay:600;ToolTip.text:"Your text beside what was last saved, before you save it"}
            IconButton {objectName:"EditorCompare";symbol:"transfer";text:"Compare\u2026";enabled:editor.loaded;onClicked:compareMenu.popup();ToolTip.visible:hovered;ToolTip.delay:600;ToolTip.text:"This file beside another one"
                IconMenu {id:compareMenu;objectName:"EditorCompareMenu"
                    Controls.MenuItem {objectName:"CompareServer";text:editor.source==="This computer"?"With the file as it is on disk now":"With the file on the server now";enabled:!editor.busy;onTriggered:compareView.showServer()}
                    Controls.MenuItem {objectName:"CompareRemote";text:"With another remote file\u2026";onTriggered:compareWith.show()}
                    Controls.MenuItem {objectName:"CompareLocal";text:"With a file on this computer\u2026";onTriggered:compareLocal.open()}
                    IconMenu {id:compareOpen;title:"With an open file";enabled:editor.otherDocuments.length>0
                        Repeater {model:editor.otherDocuments
                            Controls.MenuItem {required property var modelData;text:AppStyle.Typography.plain(modelData.safe(modelData.fileName)+(modelData.source.length?" ("+modelData.safe(modelData.source)+")":""));onTriggered:compareView.showDocument(modelData)}
                        }
                    }
                }
            }
            IconButton {symbol:"refresh";text:"Reload";enabled:!editor.busy && editor.version.length>0;onClicked:{if(editor.dirty)reloadDialog.open();else editor.reload()}}
            IconButton {symbol:"export";text:"Save local copy…";enabled:editor.loaded;onClicked:{localDialog.selectedFile=editor.manager.download_file_url(editor.fileName);localDialog.open()}}
            UiCheckBox {id:wrap;text:"Wrap lines"}
            UiCheckBox {id:lineNumbers;objectName:"EditorShowLines";text:"Line numbers";checked:true;enabled:!wrap.checked}
            UiCheckBox {id:colours;objectName:"EditorColours";text:"Colours";checked:true;visible:editor.language.length>0}
            IconButton {objectName:"EditorHelpChangeButton";symbol:"edit";text:"Ask AI\u2026";enabled:help.usable;onClicked:help.askForChange();ToolTip.visible:hovered;ToolTip.delay:600;ToolTip.text:"Have the AI model you chose change what is selected, or write at the cursor (Ctrl+K)"}
            }
            UiTextField {id:findField;Layout.alignment:Qt.AlignTop;Layout.preferredWidth:180;Layout.minimumWidth:80;placeholderText:"Find";selectByMouse:true;onAccepted:editor.find(false)}
            IconButton {Layout.alignment:Qt.AlignTop;symbol:"find";text:"Next";onClicked:editor.find(false)}
        }
        RowLayout {
            Layout.fillWidth:true;Layout.fillHeight:true;spacing:0
        Rectangle {
            id:gutter;objectName:"EditorLineNumbers";visible:lineNumbers.checked && !wrap.checked;Layout.fillHeight:true;Layout.preferredWidth:visible?numbers.implicitWidth+12:0;color:AppStyle.Theme.color("#111111");clip:true
            Text {
                id:numbers;x:6;y:area.topPadding-scroller.contentItem.contentY;color:AppStyle.Theme.color("#6a6a6a");font:area.font;horizontalAlignment:Text.AlignRight;textFormat:Text.PlainText
                // Recounted only when the number of lines changes.
                property int count:0
                text:{let lines=[];for(let i=1;i<=count;i++)lines.push(i);return lines.join("\n")}
                Component.onCompleted:count=Qt.binding(function(){return Math.max(1,area.lineCount)})
            }
        }
        ScrollView {
            id:scroller;Layout.fillWidth:true;Layout.fillHeight:true;clip:true
            TextArea {
                id:area;readOnly:!editor.loaded || editor.protectedText;textFormat:TextEdit.PlainText;selectByMouse:true;persistentSelection:true;color:AppStyle.Theme.color("#dedede");selectionColor:AppStyle.Theme.color("#42637a");selectedTextColor:AppStyle.Theme.color("#ffffff")
                wrapMode:wrap.checked?TextEdit.Wrap:TextEdit.NoWrap;tabStopDistance:fontMetrics.averageCharacterWidth*editor.tabColumns;font.family:Qt.platform.os==="windows"?"Consolas":"DejaVu Sans Mono";font.pixelSize:AppStyle.Typography.px(13);padding:6
                background:Rectangle {color:AppStyle.Theme.color("#151515")}
                // Colouring the text says it changed too, so the text itself is compared until it did.
                onTextChanged:if(!editor.loading && editor.loaded && !editor.dirty && area.text!==editor.unchangedText)editor.dirty=true
                onCursorPositionChanged:cursorRead.restart()
                Keys.onPressed:function(event){if(help.keyed(event.key,event.modifiers) || editor.keyed(event.key,event.modifiers,event.text))event.accepted=true}
                // Words and an AI model's completion, at the cursor.
                EditorHelp {id:help;objectName:"EditorHelp";anchors.fill:parent;editor:editor;area:area;view:Qt.rect(scroller.contentItem.contentX,scroller.contentItem.contentY,scroller.width,scroller.height)}
                FontMetrics {id:fontMetrics;font:area.font}
            }
        }
        }
        SyntaxHighlight {id:highlight;document:area.textDocument;language:colours.checked?editor.definition:({});colours:editor.languages.colours;light:AppStyle.Theme.isLight}
        RowLayout {
            Layout.fillWidth:true;Layout.margins:6;spacing:12
            UiLabel {text:editor.message;textFormat:Text.PlainText;elide:Text.ElideRight;Layout.fillWidth:true;font.pixelSize:AppStyle.Typography.px(11);color:editor.failed?AppStyle.Theme.color("#e4b16b"):AppStyle.Theme.color("#aaaaaa")}
            UiLabel {visible:editor.loaded;text:"Ln "+editor.line+", Col "+editor.column+"   "+editor.endingName()+(editor.bom?" BOM":"");textFormat:Text.PlainText;font.pixelSize:AppStyle.Typography.px(11);color:AppStyle.Theme.color("#aaaaaa")}
            UiComboBox {
                id:languageChoice;objectName:"EditorLanguage";visible:editor.loaded;model:editor.languageChoices.map(l=>l.name);implicitHeight:AppStyle.Density.height;font.pixelSize:AppStyle.Typography.px(11)
                currentIndex:chosenIndex()
                function chosenIndex(){return Math.max(0,editor.languageChoices.findIndex(l=>l.id===editor.chosenLanguage))}
                onActivated:function(index){editor.chosenLanguage=editor.languageChoices[index].id;currentIndex=Qt.binding(chosenIndex)}
                ToolTip.visible:hovered;ToolTip.text:"The file's language: its colours, and how its lines are indented"
            }
            IconButton {objectName:"EditorLanguages";visible:editor.loaded && !!editor.host;symbol:"settings";text:"Languages…";font.pixelSize:AppStyle.Typography.px(11);onClicked:editor.host.editLanguages(editor.language)}
            IconButton {objectName:"EditorHelpSetUp";visible:editor.loaded && !!editor.host;symbol:"settings";text:help.chosen.active?"AI: "+help.chosen.label:"AI\u2026";font.pixelSize:AppStyle.Typography.px(11);Layout.maximumWidth:240;onClicked:editor.host.setUpHelp()
                ToolTip.visible:hovered;ToolTip.text:"AI help: Ctrl+Space completes at the cursor. "+(help.chosen.active?"It asks "+help.chosen.label+(help.chosen.outside?", outside this computer.":"."):"Choose a model for it here.")}
            UiLabel {visible:editor.loaded;text:"Save as";font.pixelSize:AppStyle.Typography.px(11);color:AppStyle.Theme.color("#aaaaaa")}
            UiComboBox {id:encodingChoice;objectName:"EditorEncoding";visible:editor.loaded;enabled:!editor.busy && !editor.protectedText;model:editor.encodings.map(e=>e.name);implicitHeight:AppStyle.Density.height;font.pixelSize:AppStyle.Typography.px(11);onActivated:editor.saveAs(editor.encodings[currentIndex].id)
                ToolTip.visible:hovered;ToolTip.text:editor.guessedEncoding?"Worked out from the file, which had no mark saying":"The encoding saving writes"}
            IconButton {objectName:"EditorReopen";visible:editor.loaded;enabled:!editor.busy;symbol:"refresh";text:"Reopen as…";font.pixelSize:AppStyle.Typography.px(11);onClicked:reopenMenu.popup()
                IconMenu {id:reopenMenu
                    Repeater {model:editor.encodings.slice(0,5)
                        Controls.MenuItem {required property var modelData;text:modelData.name;onTriggered:{if(editor.dirty){reopenTarget.value=modelData.id;reopenDialog.open()}else editor.reopenAs(modelData.id)}}
                    }
                    IconMenu {title:"Other encodings"
                        Repeater {model:editor.encodings.slice(5)
                            Controls.MenuItem {required property var modelData;text:modelData.name;onTriggered:{if(editor.dirty){reopenTarget.value=modelData.id;reopenDialog.open()}else editor.reopenAs(modelData.id)}}
                        }
                    }
                }
            }
            UiLabel {text:editor.safe(editor.path);textFormat:Text.PlainText;elide:Text.ElideMiddle;Layout.maximumWidth:320;font.pixelSize:AppStyle.Typography.px(11);color:AppStyle.Theme.color("#aaaaaa")}
        }
    }
    // The files open in the editor's other tabs, in every window.
    readonly property var otherDocuments:(host && host.hub?[].concat(...host.hub.editorWindows.map(w=>w.documents)):host?host.documents:[]).filter(d=>d!==editor && d.loaded)
    EditorCompare {id:compareView;objectName:"EditorComparison";anchors.fill:parent;editor:editor}
    EditorCompareWith {id:compareWith;editor:editor}
    UiFileDialog {id:compareLocal;title:"Compare with a file on this computer";fileMode:NativeDialogs.FileDialog.OpenFile;onAccepted:compareView.showLocal(editor.manager.local_file_path(selectedFile.toString()))}
    UiFileDialog {id:localDialog;title:"Save a local copy";fileMode:NativeDialogs.FileDialog.SaveFile;onAccepted:editor.saveLocal(selectedFile.toString())}
    UiDialog {id:conflictDialog;parent:Controls.Overlay.overlay;anchors.centerIn:parent;modal:true;width:Math.min(520,parent.width-40);title:"File changed on the server";standardButtons:Dialog.NoButton;closePolicy:Popup.CloseOnEscape
        contentItem:ColumnLayout {spacing:AppStyle.Density.gap
            UiLabel {id:conflictText;textFormat:Text.PlainText;wrapMode:Text.WordWrap;Layout.fillWidth:true}
            UiLabel {text:"Overwrite replaces the server's version with yours. Reload discards your edits. Compare shows the two beside each other. Keep editing lets you save a local copy first.";textFormat:Text.PlainText;wrapMode:Text.WordWrap;Layout.fillWidth:true;font.pixelSize:AppStyle.Typography.px(11);color:AppStyle.Theme.color("#aaaaaa")}
            RowLayout {Layout.alignment:Qt.AlignHCenter
                IconButton {symbol:"accept";text:"Overwrite";onClicked:editor.resolveConflict("overwrite")}
                IconButton {symbol:"refresh";text:"Reload";onClicked:editor.resolveConflict("reload")}
                IconButton {objectName:"ConflictCompare";symbol:"transfer";text:"Compare";onClicked:{editor.resolveConflict("keep");compareView.showServer()}}
                IconButton {symbol:"close";text:"Keep editing";onClicked:editor.resolveConflict("keep")}
            }
        }
    }
    UiDialog {id:unsavedDialog;parent:Controls.Overlay.overlay;anchors.centerIn:parent;modal:true;width:Math.min(460,parent.width-40);title:"Unsaved changes";standardButtons:Dialog.NoButton;closePolicy:Popup.CloseOnEscape;onRejected:editor.stayOpen()
        contentItem:ColumnLayout {spacing:AppStyle.Density.gap
            UiLabel {text:"Save your changes to "+editor.safe(editor.fileName)+"?";textFormat:Text.PlainText;wrapMode:Text.Wrap;Layout.fillWidth:true}
            RowLayout {Layout.alignment:Qt.AlignHCenter
                IconButton {symbol:"save";text:"Save";onClicked:editor.answerUnsaved("save")}
                IconButton {symbol:"delete";text:"Discard";onClicked:editor.answerUnsaved("discard")}
                IconButton {objectName:"UnsavedPreview";symbol:"view";text:"Preview changes";onClicked:{editor.answerUnsaved("cancel");compareView.showSaved()}}
                IconButton {symbol:"cancel";text:"Cancel";onClicked:editor.answerUnsaved("cancel")}
            }
        }
    }
    QtObject {id:reopenTarget;property string value:""}
    UiDialog {id:reopenDialog;parent:Controls.Overlay.overlay;anchors.centerIn:parent;modal:true;width:Math.min(460,parent.width-40);title:"Discard your changes?";standardButtons:Dialog.Yes|Dialog.No
        UiLabel {text:"Reopening the file as "+editor.encodingName(reopenTarget.value)+" replaces your edits with the server's version.";width:420;textFormat:Text.PlainText;wrapMode:Text.WordWrap}
        onAccepted:editor.reopenAs(reopenTarget.value)
    }
    UiDialog {id:reloadDialog;parent:Controls.Overlay.overlay;anchors.centerIn:parent;modal:true;width:Math.min(460,parent.width-40);title:"Discard your changes?";standardButtons:Dialog.NoButton;closePolicy:Popup.CloseOnEscape
        contentItem:ColumnLayout {spacing:AppStyle.Density.gap
            UiLabel {text:"Reloading replaces your edits with the server's version.";textFormat:Text.PlainText;wrapMode:Text.WordWrap;Layout.fillWidth:true}
            RowLayout {Layout.alignment:Qt.AlignHCenter
                IconButton {symbol:"refresh";text:"Reload";onClicked:{reloadDialog.close();editor.reload()}}
                IconButton {symbol:"cancel";text:"Cancel";onClicked:reloadDialog.close()}
            }
        }
    }
}
