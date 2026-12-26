import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts
import app.linxterm
import LinXTerm.Style 1.0 as AppStyle
import LinXTerm.Fun 1.0

// Escape and the same small, clickable hint end every effect.
Item {
    id:fun
    objectName:"FunOverlay"
    readonly property string jokeScene:joke.scene || ""
    function usesPicture(id){
        if(id==="jokes")return jokeScene!==""
        return ["melt","steel","rain","collapse","modem","crt","virus","calm","answer","leet","christmas","newyear"].includes(id)
    }
    readonly property bool hasPicture: usesPicture(effect)
    readonly property bool wholeWindow: running
    readonly property alias surface: picture
    property var controller:null
    property var catalog:({effects:[],jokes:[],calm:[]})
    property string effect:""
    property bool still:false
    // For the window's check: how evenly the last one ran.
    property var rhythm:null
    readonly property var hammer: hammerLoader.item
    property Item previousFocus: null
    property var joke:({word:"",text:""})
    readonly property bool running:effect!==""
    readonly property string effectName:(catalog.effects.find(e=>e.id===effect) || {name:""}).name
    signal stopped()
    visible:running
    z:1000

    function call(name,payload){return JSON.parse(controller.sessionManager.action(name,JSON.stringify(payload || {})))}
    function sound(name){call("fun_sound",{name:name})}
    function start(id,data,still,jokeWord,localYear){
        stop()
        fun.catalog=data;fun.still=still
        previousFocus=controller.activeFocusItem
        if(id==="jokes"){
            const jokes=data.jokes || []
            const chosen=jokeWord ? jokes.find(j=>j.word===jokeWord) : jokes[Math.floor(Math.random()*jokes.length)]
            if(!chosen)return false
            joke=chosen
        }
        if(usesPicture(id)){
            // Capture before the effect or its stop hint becomes visible.
            const rails=id==="steel" ? controller.meltRails() : id==="virus" ? controller.bugBars()
                      : id==="calm" ? controller.aquariumLayout() : id==="leet" ? controller.leetLayout()
                      : id==="newyear" ? {year:localYear}
                      : id==="jokes" && jokeScene==="picnic" ? {icons:controller.toolbarIconBoxes()}
                      : id==="jokes" && jokeScene==="fubar" ? controller.fubarLayout()
                      : id==="jokes" && jokeScene==="dns" ? controller.dnsLayout()
                      : id==="jokes" && jokeScene==="shipping" ? controller.shippingLayout(joke) : {}
            if(!picture.begin(controller,id==="jokes" ? jokeScene : id,rails,still))return false
        }
        effect=id
        forceActiveFocus()
        const cue=({modem:"modem",crt:"crt",calm:"chime",virus:"alarm",melt:"drips",steel:"furnace",
                    rain:"rain",collapse:"collapse",answer:"answer",leet:"leet"})[id]
        if(id==="jokes" && hasPicture && !still)sound(jokeScene)
        if((id==="christmas" || id==="newyear") && !still)sound(id)
        if(cue && !(still && ["virus","calm","answer","leet"].includes(id)))sound(cue)
        return true
    }
    function stop(){
        if(!running)return
        const restore=previousFocus
        previousFocus=null
        if(hasPicture)picture.clear()
        effect="";call("fun_stop_sound",{})
        if(restore && restore.visible && restore.enabled)restore.forceActiveFocus()
        stopped()
    }
    Keys.onShortcutOverride: function(event) { if(event.key===Qt.Key_Escape)event.accepted=true }
    Keys.onEscapePressed:stop()
    Keys.onPressed:function(event){event.accepted=true}

    // A click ends it, except where the hammer is working.
    MouseArea {
        anchors.fill:parent;hoverEnabled:true;acceptedButtons:Qt.AllButtons
        preventStealing:true
        cursorShape:fun.effect==="hammer"?Qt.BlankCursor:Qt.ArrowCursor
        onPositionChanged:function(mouse){
            if(fun.hammer){fun.hammer.aimX=mouse.x;fun.hammer.aimY=mouse.y}
            if(fun.hasPicture && !fun.still)picture.pointer(mouse.x,mouse.y)
        }
        onWheel:function(wheel){wheel.accepted=true}
        onPressed:function(mouse){
            if(fun.hammer && mouse.button===Qt.LeftButton)fun.hammer.strike(mouse.x,mouse.y)
        }
        onClicked:function(mouse){
            if(fun.effect!=="hammer" || mouse.button===Qt.RightButton)fun.stop()
        }
    }

    FunSurface {
        id: picture
        anchors.fill: parent
        visible: fun.hasPicture
        Accessible.role: Accessible.Graphic
        Accessible.name: fun.effectName
        Accessible.description: fun.effect==="modem" ? "A pretend modem loses its connection when someone picks up the phone. NO CARRIER."
                              : fun.effect==="christmas" ? "Ants tow a beetle in a sleigh. A hamster unwraps the red button and lights up the village. One ant presses it again and buries them in snow. Merry Christmas!"
                              : fun.effect==="newyear" ? "Midnight sends the clock from 1999 to 1900. The Y2K bug fixes the century. A hamster winds the clock forward to this year and fireworks go off. Happy New Year!"
                              : fun.effect==="crt" ? "A green screen loses its simulated dial-up connection. NO CARRIER."
                              : fun.effect==="calm" ? "An aquarium fills the window. Fish swim among bubbles and a green beetle floats past in a snorkel."
                              : fun.effect==="answer" ? "The window spirals into a black hole. Stars form 42. Answer calculated successfully. Original question lost. A beetle in a spacesuit pulls the plug."
                              : fun.effect==="leet" ? "A green beam turns the window into leetspeak. A masked typist announces 1'M 1N! and accidentally undoes it all with Ctrl+Z."
                              : fun.effect==="jokes" && fun.jokeScene==="fubar" ? fun.joke.word+". A hamster presses the spare button. The window collapses in a blizzard of printouts. Ants rebuild it. The hamster lifts the status bar and a beetle sweeps the leftover screw underneath. "+fun.joke.text
                              : fun.effect==="jokes" && fun.jokeScene==="id10t" ? fun.joke.word+". A hamster powers a pretend firmware update with his wheel. A beetle covers the red button. The hamster pulls a spare out of his cheek. "+fun.joke.text
                              : fun.effect==="jokes" && fun.jokeScene==="layer8" ? fun.joke.word+". A beetle checks seven network layers. A hamster presses the forbidden button and the beetle stamps Layer 8 failure. One tiny paw presses it again. "+fun.joke.text
                              : fun.effect==="jokes" && fun.jokeScene==="picnic" ? fun.joke.word+". Ants steal the picnic, then carry away the hamster and his office chair. He keeps eating his sandwich. "+fun.joke.text
                              : fun.effect==="jokes" && fun.jokeScene==="pebkac" ? fun.joke.word+". A hamster detective follows paw prints back to his own feet, hides the magnifying glass and rolls away on the office chair. "+fun.joke.text
                              : fun.effect==="jokes" && fun.jokeScene==="dns" ? fun.joke.word+". A green beetle gets tangled in network cables, pulls out a yellow DNS cable and shrugs. "+fun.joke.text
                              : fun.effect==="jokes" && fun.jokeScene==="reboot" ? fun.joke.word+" A green beetle finds the cable, gets a cartoon shock and gives a thumbs-up. "+fun.joke.text
                              : fun.effect==="jokes" ? fun.joke.word+". A green beetle tries to pack the window but the toolbar keeps popping out. "+fun.joke.text
                              : fun.effect==="virus" ? "A Fun mode joke. Pixel bugs eat a picture of the window. A vacuum restores it and one bug peeks out." : ""
        onFinished: { fun.rhythm=rhythm();fun.stop() }
    }
    // Shows the picture that is due at each refresh of the screen.
    FrameAnimation { running:picture.playing;onTriggered:picture.step() }

    Loader {
        id: hammerLoader
        anchors.fill: parent
        active: fun.effect==="hammer"
        sourceComponent: HammerEffect {
            still: fun.still
            onHit: function(sound) { if(fun.catalog.settings.sound)fun.sound(sound) }
        }
    }

    // Keep the joke explicit even when it starts by chance.
    Rectangle {
        visible: fun.effect==="virus"
        anchors.top: parent.top; anchors.right: parent.right; anchors.margins: 10
        color:"#e6101822"; radius:5
        width:Math.min(parent.width-20,joking.implicitWidth+22); height:joking.height+12
        anchors.topMargin:width+hint.width+30>parent.width ? hint.height+16 : 10
        Text {
            id:joking; objectName:"FunVirusJoke"; anchors.centerIn:parent
            width:parent.width-22; wrapMode:Text.WordWrap
            text:"This is a joke. Only pixels get eaten."
            color:"#d1ff9b"; font.pixelSize:AppStyle.Typography.px(12)
        }
    }

    // A card for the quieter jokes.
    Rectangle {
        anchors.fill:parent;visible:fun.effect==="jokes" && !fun.hasPicture;color:"#cc000000"
        Rectangle {
            anchors.centerIn:parent;width:Math.min(parent.width-40,620);height:card.implicitHeight+40;radius:10;color:AppStyle.Theme.color("#1f2327");border.color:AppStyle.Theme.color("#4da3ff")
            ColumnLayout {
                id:card;anchors.centerIn:parent;width:parent.width-40;spacing:12
                UiLabel {objectName:"FunJokeWord";Layout.alignment:Qt.AlignHCenter;visible:fun.effect==="jokes";text:fun.joke.word;font.bold:true;font.pixelSize:AppStyle.Typography.px(36);color:"#ffd166"}
                UiLabel {Layout.fillWidth:true;visible:fun.effect==="jokes";horizontalAlignment:Text.AlignHCenter;wrapMode:Text.WordWrap;color:"#e8e8e8";font.pixelSize:AppStyle.Typography.px(15);text:fun.joke.text}
            }
        }
    }

    AbstractButton {
        id: hint
        objectName: "FunStop"
        anchors.top: parent.top; anchors.left: parent.left; anchors.margins: 10
        text: "Press Esc to stop"
        Accessible.description: "Stop " + fun.effectName + " in Fun mode"
        hoverEnabled: true
        horizontalPadding: 11; verticalPadding: 6
        implicitWidth: implicitContentWidth + leftPadding + rightPadding
        implicitHeight: implicitContentHeight + topPadding + bottomPadding
        background: Rectangle {
            radius: 5; color: hint.hovered ? "#ee283647" : "#cf101822"
            border.color: hint.visualFocus ? "white" : "#50ffffff"
        }
        contentItem: Text {
            text: hint.text; color: "white"; font.pixelSize: AppStyle.Typography.px(12)
        }
        onClicked: fun.stop()
    }
}
