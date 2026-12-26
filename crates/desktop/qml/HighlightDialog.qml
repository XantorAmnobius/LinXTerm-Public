import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts
import QtQuick.Dialogs as NativeDialogs
import app.linxterm
import LinXTerm.Style 1.0 as AppStyle

// Words and patterns coloured in terminals, with a guide to
// regular expressions and a tester. Display only: what is sent, logged or copied is unchanged.
UiDialog {
    id:dialog
    property var host
    property var sets:[]
    property int chosen:0
    property bool keepProgramColors:true
    property string message:""
    // The tester: which rule it was opened from, and the text it tries the pattern on.
    property int testing:-1
    property var tested:({matches:[],explained:[],error:""})
    modal:true;anchors.centerIn:parent;width:Math.min(900,parent.width-40);height:Math.min(720,parent.height-40);title:"Terminal highlighting";standardButtons:Dialog.NoButton

    function call(name,payload){return host.action(name,payload||{})}
    // A rule as the window edits it: words in one comma-separated field, or a pattern.
    function shown(rule){return {name:rule.name,enabled:rule.enabled!==false,kind:rule.pattern&&rule.pattern.length?"pattern":"words",
        text:rule.pattern&&rule.pattern.length?rule.pattern:(rule.words||[]).join(", "),case_sensitive:rule.case_sensitive===true,whole_word:rule.whole_word!==false,
        foreground:rule.foreground||"",background:rule.background||"",bold:rule.bold===true,underline:rule.underline===true}}
    function stored(rule){const value={name:rule.name,enabled:rule.enabled,case_sensitive:rule.case_sensitive,whole_word:rule.whole_word,foreground:rule.foreground.trim(),background:rule.background.trim(),bold:rule.bold,underline:rule.underline}
        if(rule.kind==="pattern"){value.pattern=rule.text}else{value.words=rule.text.split(",").map(w=>w.trim()).filter(w=>w.length)}
        return value}
    function use(highlighting){sets=highlighting.sets.map(s=>({id:s.id,name:s.name,on:s.on,rules:s.rules.map(shown)}));keepProgramColors=highlighting.keep_program_colors!==false;chosen=Math.min(chosen,Math.max(0,sets.length-1))}
    function current(){return {sets:sets.map(s=>({id:s.id,name:s.name,on:s.on,rules:s.rules.map(stored)})),keep_program_colors:keepProgramColors}}
    function load(){
        const saved=host.preferences.highlighting
        if(saved){use(saved)}else{const r=call("highlight_defaults");if(r.ok)use(r.value)}
        message=""
    }
    function starters(){const r=call("highlight_defaults");if(r.ok){use(r.value);message="LinXTerm's starter sets are back. Save to keep them."}}
    function save(){
        const r=host.action("preferences",Object.assign({},host.preferences,{highlighting:current()}))
        message=r.ok?"Saved. Every terminal shows it now.":r.error
        return r.ok
    }
    // Sets shared apart from the configuration: the chosen set exported, a file's sets added here.
    // Neither is kept until Save.
    function exportTo(path,all){
        const ids=all||!sets.length?[]:[sets[chosen].id]
        const r=call("highlight_export",{highlighting:current(),ids:ids,path:path})
        message=r.ok?(all?"Exported every set to ":"Exported "+sets[chosen].name+" to ")+path+".":r.error
        return r.ok
    }
    function importFrom(path){
        const r=call("highlight_import",{highlighting:current(),path:path})
        if(!r.ok){message=r.error;return false}
        use(r.value.highlighting);chosen=sets.length-1
        message="Added "+r.value.added.join(", ")+". Save to keep "+(r.value.added.length===1?"it.":"them.")
        return true
    }
    property bool exportAll:false
    UiFileDialog {id:exportFile;title:dialog.exportAll?"Export every highlighting set":"Export the highlighting set";fileMode:NativeDialogs.FileDialog.SaveFile
        nameFilters:["LinXTerm highlighting (*.json)"];defaultSuffix:"json";onAccepted:dialog.exportTo(dialog.host.manager.local_file_path(selectedFile.toString()),dialog.exportAll)}
    UiFileDialog {id:importFile;title:"Import highlighting sets";nameFilters:["LinXTerm highlighting (*.json)","All files (*)"]
        onAccepted:dialog.importFrom(dialog.host.manager.local_file_path(selectedFile.toString()))}
    function changeSet(index,field,value){const next=sets.slice();next[index]=Object.assign({},next[index]);next[index][field]=value;sets=next}
    function changeRule(index,field,value){const set=Object.assign({},sets[chosen]);const rules=set.rules.slice();rules[index]=Object.assign({},rules[index]);rules[index][field]=value;set.rules=rules;const next=sets.slice();next[chosen]=set;sets=next}
    function addSet(){let n=1;while(sets.some(s=>s.id==="set-"+n))n++;sets=sets.concat([{id:"set-"+n,name:"My words "+n,on:true,rules:[]}]);chosen=sets.length-1}
    function removeSet(){if(!sets.length)return;const next=sets.slice();next.splice(chosen,1);sets=next;chosen=Math.max(0,chosen-1)}
    function addRule(kind){if(!sets.length)addSet();const set=Object.assign({},sets[chosen]);set.rules=set.rules.concat([{name:kind==="pattern"?"New pattern":"New words",enabled:true,kind:kind,text:"",case_sensitive:false,whole_word:true,foreground:"#ffd75f",background:"",bold:false,underline:false}]);const next=sets.slice();next[chosen]=set;sets=next;ruleList.positionViewAtEnd()}
    function removeRule(index){const set=Object.assign({},sets[chosen]);const rules=set.rules.slice();rules.splice(index,1);set.rules=rules;const next=sets.slice();next[chosen]=set;sets=next}

    // The tester tries the pattern field's rule on the sample and explains its parts.
    function openTester(index){
        testing=index
        const rule=index>=0?sets[chosen].rules[index]:{kind:"pattern",text:"",case_sensitive:false,whole_word:true}
        testPattern.text=rule.text;testWords.checked=rule.kind==="words";testCase.checked=rule.case_sensitive;testWhole.checked=rule.whole_word
        if(!sample.text.length)sample.text=(host.frame && host.frame.plain)||"Mon 18 Nov 10:04 sshd[812]: error: connection refused from 192.0.2.7\nwarning: disk /var is 91% full\nbackup finished OK at 2026-11-18 10:05:12"
        tester.open();retest()
    }
    function retest(){
        const rule={name:"Test",case_sensitive:testCase.checked,whole_word:testWhole.checked,underline:true}
        if(testWords.checked)rule.words=testPattern.text.split(",").map(w=>w.trim()).filter(w=>w.length);else rule.pattern=testPattern.text
        if(!testPattern.text.trim().length){tested={matches:[],explained:[],error:""};return}
        const r=call("highlight_test",{rule:rule,sample:sample.text})
        tested=r.ok?r.value:{matches:[],explained:[],error:r.error}
    }
    function escaped(text){return text.replace(/&/g,"&amp;").replace(/</g,"&lt;").replace(/>/g,"&gt;")}
    // The sample with each match marked, from character offsets.
    function marked(){
        const chars=Array.from(sample.text);let out="",at=0
        for(const m of tested.matches){out+=escaped(chars.slice(at,m[0]).join(""))+"<span style=\"background-color:#806a00;color:#ffffff\">"+escaped(chars.slice(m[0],m[1]).join(""))+"</span>";at=m[1]}
        return "<pre style=\"margin:0;white-space:pre-wrap\">"+out+escaped(chars.slice(at).join(""))+"</pre>"
    }
    function useTested(){
        if(testing<0)return
        changeRule(testing,"kind",testWords.checked?"words":"pattern");changeRule(testing,"text",testPattern.text)
        changeRule(testing,"case_sensitive",testCase.checked);changeRule(testing,"whole_word",testWhole.checked)
        tester.close()
    }
    onOpened:load()

    contentItem:ColumnLayout {spacing:AppStyle.Density.gap
        UiLabel {text:"Colour words and patterns in every terminal. This changes only how the screen looks: what is sent, logged, copied or read by agents stays as it was.";wrapMode:Text.WordWrap;Layout.fillWidth:true;color:AppStyle.Theme.color("#9a9a9a")}
        RowLayout {Layout.fillWidth:true;Layout.fillHeight:true;spacing:12
            ColumnLayout {Layout.preferredWidth:220;Layout.fillHeight:true
                UiLabel {text:"Sets";font.bold:true}
                ListView {id:setList;objectName:"HighlightSets";Layout.fillWidth:true;Layout.fillHeight:true;clip:true;model:dialog.sets;boundsBehavior:Flickable.StopAtBounds
                    delegate:Rectangle {required property var modelData;required property int index
                        width:setList.width;height:AppStyle.Density.rowHeight+6;color:index===dialog.chosen?AppStyle.Theme.color("#2f4f6f"):"transparent"
                        MouseArea {anchors.fill:parent;onClicked:dialog.chosen=index}
                        RowLayout {anchors.fill:parent;anchors.leftMargin:4
                            UiCheckBox {Accessible.name:modelData.name;checked:modelData.on;onToggled:dialog.changeSet(index,"on",checked)}
                            UiLabel {text:modelData.name;elide:Text.ElideRight;Layout.fillWidth:true}
                        }
                    }
                }
                RowLayout {IconButton {symbol:"add";text:"New set";onClicked:dialog.addSet()} IconButton {symbol:"delete";text:"Remove";enabled:dialog.sets.length>0;onClicked:dialog.removeSet()}}
                RowLayout {IconButton {objectName:"HighlightImport";symbol:"import";text:"Import…";onClicked:importFile.open()}
                    IconButton {objectName:"HighlightExport";symbol:"export";text:"Export…";enabled:dialog.sets.length>0;onClicked:{dialog.exportAll=false;exportFile.open()}
                        ToolTip.visible:hovered;ToolTip.text:"Export the chosen set to a file of its own"}
                    IconButton {objectName:"HighlightExportAll";symbol:"export";text:"All…";enabled:dialog.sets.length>0;onClicked:{dialog.exportAll=true;exportFile.open()}
                        ToolTip.visible:hovered;ToolTip.text:"Export every set to one file"}}
                IconButton {symbol:"undo";text:"Starter sets";onClicked:dialog.starters()}
                UiCheckBox {objectName:"HighlightKeepColours";text:"Leave colours programs chose";checked:dialog.keepProgramColors;onToggled:dialog.keepProgramColors=checked}
            }
            ColumnLayout {Layout.fillWidth:true;Layout.fillHeight:true
                RowLayout {Layout.fillWidth:true;visible:dialog.sets.length>0
                    UiLabel {text:"Set name"}
                    UiTextField {Layout.fillWidth:true;text:dialog.sets.length?dialog.sets[dialog.chosen].name:"";onEditingFinished:dialog.changeSet(dialog.chosen,"name",text)}
                }
                ListView {id:ruleList;objectName:"HighlightRules";Layout.fillWidth:true;Layout.fillHeight:true;clip:true;spacing:6;boundsBehavior:Flickable.StopAtBounds
                    model:dialog.sets.length?dialog.sets[dialog.chosen].rules:[]
                    ScrollBar.vertical:ScrollBar {}
                    delegate:Rectangle {required property var modelData;required property int index
                        width:ruleList.width-12;height:ruleColumn.implicitHeight+10;color:AppStyle.Theme.color("#262626");radius:3
                        ColumnLayout {id:ruleColumn;anchors.fill:parent;anchors.margins:5;spacing:3
                            RowLayout {Layout.fillWidth:true
                                UiCheckBox {Accessible.name:"Use "+modelData.name;checked:modelData.enabled;onToggled:dialog.changeRule(index,"enabled",checked)}
                                UiTextField {Accessible.name:"Rule name";Layout.preferredWidth:150;text:modelData.name;onEditingFinished:dialog.changeRule(index,"name",text)}
                                UiComboBox {Accessible.name:"Kind of rule";Layout.preferredWidth:110;model:["Words","Pattern"];currentIndex:modelData.kind==="pattern"?1:0;onActivated:function(i){dialog.changeRule(index,"kind",i===1?"pattern":"words")}}
                                UiTextField {objectName:"HighlightRuleText";Layout.fillWidth:true;font.family:"monospace";text:modelData.text;placeholderText:modelData.kind==="pattern"?"A regular expression, such as \\d+ ms":"Words, separated by commas";onEditingFinished:dialog.changeRule(index,"text",text)}
                                IconButton {symbol:"find";text:"Test…";onClicked:dialog.openTester(index)}
                                IconButton {symbol:"delete";text:"";ToolTip.visible:hovered;ToolTip.text:"Remove this rule";onClicked:dialog.removeRule(index)}
                            }
                            RowLayout {Layout.fillWidth:true;Layout.leftMargin:30
                                UiLabel {text:"Text"}
                                Rectangle {width:16;height:16;radius:2;border.color:"#808080";color:/^#[0-9a-fA-F]{6}$/.test(modelData.foreground)?modelData.foreground:"transparent"}
                                UiTextField {Accessible.name:"Text colour";Layout.preferredWidth:80;text:modelData.foreground;placeholderText:"#rrggbb";onEditingFinished:dialog.changeRule(index,"foreground",text)}
                                UiLabel {text:"Background"}
                                Rectangle {width:16;height:16;radius:2;border.color:"#808080";color:/^#[0-9a-fA-F]{6}$/.test(modelData.background)?modelData.background:"transparent"}
                                UiTextField {Accessible.name:"Background colour";Layout.preferredWidth:80;text:modelData.background;placeholderText:"none";onEditingFinished:dialog.changeRule(index,"background",text)}
                                UiCheckBox {text:"Bold";checked:modelData.bold;onToggled:dialog.changeRule(index,"bold",checked)}
                                UiCheckBox {text:"Underline";checked:modelData.underline;onToggled:dialog.changeRule(index,"underline",checked)}
                                UiCheckBox {text:"Match case";checked:modelData.case_sensitive;onToggled:dialog.changeRule(index,"case_sensitive",checked)}
                                UiCheckBox {text:"Whole words";checked:modelData.whole_word;onToggled:dialog.changeRule(index,"whole_word",checked)}
                                Item {Layout.fillWidth:true}
                            }
                        }
                    }
                }
                RowLayout {IconButton {symbol:"add";text:"Add words";enabled:dialog.sets.length>0;onClicked:dialog.addRule("words")} IconButton {symbol:"add";text:"Add a pattern";enabled:dialog.sets.length>0;onClicked:dialog.addRule("pattern")} IconButton {symbol:"help";text:"Pattern guide and tester…";onClicked:dialog.openTester(-1)}}
            }
        }
        RowLayout {Layout.fillWidth:true
            UiLabel {objectName:"HighlightMessage";text:dialog.message;Layout.fillWidth:true;wrapMode:Text.WordWrap;color:dialog.message.startsWith("Saved")?AppStyle.Theme.color("#8fd18f"):AppStyle.Theme.color("#f0b27a")}
            IconButton {objectName:"HighlightSave";symbol:"accept";text:"Save";onClicked:dialog.save()}
            IconButton {symbol:"cancel";text:"Close";onClicked:dialog.close()}
        }
    }

    UiDialog {
        id:tester;objectName:"HighlightTester"
        modal:true;anchors.centerIn:parent;width:Math.min(860,parent.width-30);height:Math.min(680,parent.height-30);title:"Pattern guide and tester";standardButtons:Dialog.NoButton
        contentItem:ColumnLayout {spacing:AppStyle.Density.gap
            RowLayout {Layout.fillWidth:true
                UiTextField {id:testPattern;objectName:"TesterPattern";Layout.fillWidth:true;font.family:"monospace";placeholderText:"Type a pattern, such as error|failed";onTextChanged:dialog.retest()}
                UiCheckBox {id:testWords;text:"Words, not a pattern";onToggled:dialog.retest()}
                UiCheckBox {id:testCase;text:"Match case";onToggled:dialog.retest()}
                UiCheckBox {id:testWhole;text:"Whole words";checked:true;onToggled:dialog.retest()}
            }
            UiLabel {objectName:"TesterResult";Layout.fillWidth:true;wrapMode:Text.WordWrap
                text:dialog.tested.error.length?"This pattern cannot be used: "+dialog.tested.error:(testPattern.text.trim().length?(dialog.tested.matches.length===1?"1 match":dialog.tested.matches.length+" matches")+" in the sample below.":"Type a pattern to see what it matches.")
                color:dialog.tested.error.length?AppStyle.Theme.color("#f0b27a"):AppStyle.Theme.color("#8fd18f")}
            RowLayout {Layout.fillWidth:true;Layout.fillHeight:true;spacing:10
                ColumnLayout {Layout.fillWidth:true;Layout.fillHeight:true
                    UiLabel {text:"Sample text: the terminal's screen, or your own";font.bold:true}
                    ScrollView {Layout.fillWidth:true;Layout.preferredHeight:120
                        TextArea {id:sample;objectName:"TesterSample";wrapMode:TextEdit.NoWrap;textFormat:TextEdit.PlainText;font.family:"monospace";selectByMouse:true;onTextChanged:dialog.retest()}}
                    UiLabel {text:"What matches";font.bold:true}
                    ScrollView {Layout.fillWidth:true;Layout.fillHeight:true
                        TextEdit {objectName:"TesterMarked";readOnly:true;textFormat:TextEdit.RichText;font.family:"monospace";color:AppStyle.Theme.color("#dedede");text:dialog.marked()}}
                }
                ColumnLayout {Layout.preferredWidth:320;Layout.fillHeight:true
                    UiLabel {text:"Your pattern, part by part";font.bold:true}
                    ListView {objectName:"TesterExplained";Layout.fillWidth:true;Layout.preferredHeight:150;clip:true;model:testWords.checked?[]:dialog.tested.explained
                        delegate:RowLayout {required property var modelData;width:ListView.view.width
                            UiLabel {text:modelData.token;font.family:"monospace";color:AppStyle.Theme.color("#ffd75f");Layout.preferredWidth:70;elide:Text.ElideRight}
                            UiLabel {text:modelData.meaning;wrapMode:Text.WordWrap;Layout.fillWidth:true}}}
                    UiLabel {text:"The basics";font.bold:true}
                    ScrollView {Layout.fillWidth:true;Layout.fillHeight:true
                        UiLabel {width:300;wrapMode:Text.WordWrap;textFormat:Text.PlainText;font.pixelSize:AppStyle.Typography.px(11)
                            text:"Letters and digits match themselves: error matches error.\n. any one character\n\\d a digit   \\w a letter, digit or _   \\s a space or tab\n\\b where a word starts or ends\n* any number of times   + once or more   ? optional\n{3} exactly three times   {1,3} one to three times\n[abc] one of a, b or c   [^abc] anything else   [0-9] a range\n^ the start of a line   $ its end\na|b either a or b   (…) keeps parts together\nPut \\ before . * + ? ( ) [ ] { } | ^ $ \\ to match the character itself: \\. is a full stop.\nMatch case off: Error, ERROR and error all match. Whole words on: error does not match inside terrorist."}}
                    UiLabel {text:"Examples";font.bold:true}
                    Flow {Layout.fillWidth:true;spacing:4
                        Repeater {model:[{name:"An IPv4 address",pattern:"\\d{1,3}(\\.\\d{1,3}){3}"},{name:"An error line",pattern:"^.*(error|failed).*$"},{name:"A date",pattern:"\\d{4}-\\d{2}-\\d{2}"},{name:"A percentage",pattern:"\\d+%"}]
                            IconButton {required property var modelData;symbol:"play";text:modelData.name;onClicked:{testWords.checked=false;testPattern.text=modelData.pattern}}}}
                }
            }
            RowLayout {Layout.fillWidth:true
                Item {Layout.fillWidth:true}
                IconButton {objectName:"TesterUse";symbol:"accept";text:"Use this in the rule";visible:dialog.testing>=0;onClicked:dialog.useTested()}
                IconButton {symbol:"cancel";text:"Close";onClicked:tester.close()}
            }
        }
    }
}
