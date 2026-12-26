pragma Singleton
import QtQuick
// LinXTerm's colours, dark or light. Every window and popup takes its whole palette from here, so no
// colour comes from the system theme, and every colour in the interface goes through color(), so the
// light look follows from the dark one. Dark is LinXTerm's own look and stays exactly as designed.
QtObject {
    id:theme
    property var preferences:({})
    /// "system" (the default), "dark" or "light"; an --appearance=dark|light option wins, for checks.
    readonly property string choice:{
        const forced=Qt.application.arguments.find(a=>a.startsWith("--appearance="))
        const asked=forced?forced.substring(13):preferences.appearance
        return ["dark","light"].includes(asked)?asked:"system"
    }
    // The system's own palette: LinXTerm never replaces the application palette, so this stays the
    // system's and changes with it.
    property SystemPalette systemPalette:SystemPalette {colorGroup:SystemPalette.Active}
    /// Whether the system asks for dark. Qt 6.5 and later report the system's colour scheme; Qt 6.4,
    /// the Ubuntu 24.04 build's, does not, and there the system palette's window colour decides.
    readonly property bool systemDark:{
        const hints=Qt.styleHints
        if(typeof Qt.ColorScheme!=="undefined" && hints.colorScheme!==undefined && hints.colorScheme!==Qt.ColorScheme.Unknown)
            return hints.colorScheme===Qt.ColorScheme.Dark
        return systemPalette.window.hslLightness<0.5
    }
    /// A community theme drawn over the look, as the window resolved it (see theme.rs), or null.
    property var custom:null
    onCustomChanged:cache={}
    readonly property bool isLight:custom?custom.based_on==="light":choice==="light" || (choice==="system" && !systemDark)
    readonly property string mode:isLight?"light":"dark"

    // The palette roles, set in full on every window and dialog so that nothing falls back to the system.
    readonly property color window:custom?role("window","#202020"):isLight?"#f0f0f0":"#202020"
    readonly property color windowText:custom?role("windowText","#dedede"):isLight?"#1e1e1e":"#dedede"
    readonly property color base:custom?role("base","#151515"):isLight?"#ffffff":"#151515"
    readonly property color alternateBase:custom?role("alternateBase","#252525"):isLight?"#f5f5f5":"#252525"
    readonly property color button:custom?role("button","#303030"):isLight?"#e1e1e1":"#303030"
    readonly property color brightText:"#ffffff"
    readonly property color highlight:custom?role("highlight","#42637a"):isLight?"#3d7ab0":"#42637a"
    readonly property color highlightedText:custom?role("highlightedText","#ffffff"):"#ffffff"
    /// A highlighted menu or list row, which Qt's Basic style paints with the palette's "light".
    // The fill of progress bars: a person's choice in Configuration, or the theme's.
    readonly property color progress:custom?role("progress","#4a9ad4"):isLight?"#2f7fc0":"#4a9ad4"
    property string progressChoice:""
    readonly property color progressFill:/^#[0-9a-fA-F]{6}$/.test(progressChoice)?progressChoice:progress
    readonly property color rowHighlight:custom?role("rowHighlight","#42637a"):isLight?"#cfe3f3":"#42637a"
    /// The same row pressed ("midlight"), which is also a hovered split handle.
    readonly property color rowPressed:custom?role("rowPressed","#3b5364"):isLight?"#b5d3ec":"#3b5364"
    readonly property color mid:custom?role("mid","#5a5a5a"):isLight?"#a0a0a0":"#5a5a5a"
    /// The edge of every dialog, menu, list popup and tooltip (the palette's "dark").
    readonly property color edge:custom?role("edge","#606060"):isLight?"#a8a8a8":"#606060"
    readonly property color shadow:"#000000"
    /// A border the theme may colour itself: a field being typed in ("fieldFocus"), dialog frames
    /// ("dialogEdge") and the chosen tab's outline ("tabEdge"); otherwise LinXTerm's colour for it.
    function edgeOf(name,otherwise){return custom && custom.palette && custom.palette[name]?custom.palette[name]:otherwise}
    readonly property color placeholderText:custom?role("placeholderText","#888888"):isLight?"#7a7a7a":"#888888"
    readonly property color toolTipBase:custom?role("toolTipBase","#2b2b2b"):isLight?"#fafafa":"#2b2b2b"
    readonly property color link:custom?role("link","#8fc4e8"):isLight?"#1f6fb2":"#8fc4e8"
    readonly property color linkVisited:custom?role("linkVisited","#b18ad8"):isLight?"#7a4fb0":"#b18ad8"
    readonly property color disabledText:custom?role("disabledText","#7a7a7a"):isLight?"#9a9a9a":"#7a7a7a"
    readonly property color muted:custom?role("muted","#a0a0a0"):isLight?"#5f5f5f":"#a0a0a0"

    // Colours chosen for the dark look. In light their lightness is turned round along this curve,
    // keeping hue and saturation: dark surfaces become light ones, light text dark text, and accents
    // darker, so that they read on a light surface.
    readonly property var curve:[[0,0.99],[0.125,0.945],[0.19,0.90],[0.4,0.66],[0.63,0.40],[0.87,0.12],[1,0.02]]
    /// Colours the light look chooses itself: selection blues that carry white text, and the strong
    /// tab colours whose text stays white.
    readonly property var lightChoices:({
        "#42637a":"#3d7ab0","#3b5364":"#cfe3f3","#354756":"#dbe9f5","#2d4656":"#cfe3f3","#293b48":"#dbe9f5",
        "#ffffff":"#000000","#000000":"#000000","#c62828":"#c62828","#8e24aa":"#8e24aa","#00897b":"#00897b",
        "#1e88e5":"#1e88e5","#fb8c00":"#fb8c00","#6d4c41":"#6d4c41","#546e7a":"#546e7a"
    })
    property var cache:({})
    /// A palette role in a theme: set by the theme, or drawn from its dark value.
    function role(name,dark){
        const set=custom.palette && custom.palette[name]
        return set?set:themed(dark)
    }
    /// Corner rounding for a kind of control (button, field, menu, dialog, tab, tooltip), and the
    /// width of borders: the theme's, or what LinXTerm draws without one.
    function radius(kind,otherwise){
        const value=custom && custom.shape?custom.shape[kind]:undefined
        return value===undefined || value===null?(otherwise===undefined?0:otherwise):value
    }
    readonly property int borderWidth:custom && custom.shape && custom.shape.border!==undefined && custom.shape.border!==null?custom.shape.border:1
    /// A symbol's icon: the theme's own if it has one, else LinXTerm's, in its darker version on a light
    /// look for the pale line symbols that would vanish there.
    readonly property var lightIcons:["add","back","captions","cut","db-function","db-sequence","find","forward","image","keyboard","memory","paste","redo","save","select-all","servers","session","settings","tabs-left","tabs-right","terminal","transfer","undo","view","wsl","zoom-in","zoom-out"] // scripts/make-light-icons.py
    function icon(name){
        const own=custom && custom.icons?custom.icons[name]:undefined
        if(own)return own
        return (isLight && lightIcons.indexOf(name)>=0?"qrc:/linxterm/icons/light/":"qrc:/linxterm/icons/")+name+".svg"
    }
    /// Glass: how solid menus and dialogs are, and how far what is behind them is blurred.
    readonly property real menuOpacity:custom && custom.glass?custom.glass.menus:1
    readonly property real dialogOpacity:custom && custom.glass?custom.glass.dialogs:1
    readonly property int blur:custom && custom.glass?custom.glass.blur:0
    /// Something is see-through, so what lies behind it has to be drawn.
    readonly property bool glass:menuOpacity<1 || dialogOpacity<1
    /// A colour made see-through: the theme's glass for menus and dialogs.
    function seeThrough(value,solid){const c=Qt.color(value);return Qt.rgba(c.r,c.g,c.b,c.a*solid)}
    /// A soft shadow under menus and dialogs, this many pixels deep.
    readonly property int shadowDepth:custom && custom.shape && custom.shape.shadow?custom.shape.shadow:0
    /// The theme's own font, loaded from its folder; Typography uses it when no interface font is chosen.
    property FontLoader fontLoader:FontLoader {source:theme.custom && theme.custom.font?theme.custom.font:""}
    readonly property string fontFamily:fontLoader.status===FontLoader.Ready?fontLoader.name:""
    /// A background picture the theme sets for part of the window, or null.
    function picture(kind){return custom && custom.backgrounds?custom.backgrounds[kind] || null:null}
    // The tab colours a person chooses keep their meaning in every theme.
    readonly property var fixedColours:["#c62828","#8e24aa","#00897b","#1e88e5","#fb8c00","#6d4c41","#546e7a"]
    function rgbOf(value){
        const hex=String(value).replace("#","")
        return {r:parseInt(hex.substring(0,2),16)/255,g:parseInt(hex.substring(2,4),16)/255,b:parseInt(hex.substring(4,6),16)/255}
    }
    function mix(a,b,t){return {r:a.r+(b.r-a.r)*t,g:a.g+(b.g-a.g)*t,b:a.b+(b.b-a.b)*t}}
    /// A colour chosen for the dark look, drawn through the theme. The greys run from the theme's
    /// surface (the darkest) to its text (the lightest); coloured accents take the theme's accent,
    /// attention, danger or success colour by their hue, and dark coloured backgrounds become the
    /// surface tinted with it. Exact colours the theme sets win.
    function themed(dark){
        const key=String(dark).toLowerCase()
        if(custom.exact && custom.exact[key])return custom.exact[key]
        if(fixedColours.includes(key))return dark
        if(cache[key]!==undefined)return cache[key]
        const hex=key.replace("#","")
        if(!/^([0-9a-f]{6}|[0-9a-f]{8})$/.test(hex))return dark
        const alpha=hex.length===8?parseInt(hex.substring(0,2),16)/255:1
        const c=rgbOf("#"+hex.substring(hex.length-6))
        const max=Math.max(c.r,c.g,c.b),min=Math.min(c.r,c.g,c.b),l=(max+min)/2,d=max-min
        const s=d===0?0:d/(1-Math.abs(2*l-1))
        const colours=custom.colours
        let out
        if(s<0.15 || d<0.06){
            // The window's own grey (#202020) is the theme's surface; darker greys go a little deeper
            // than it, away from the text, and lighter ones run up to the theme's text.
            const surface=rgbOf(colours.surface),text=rgbOf(colours.text)
            if(l<=0.125){
                const deeper=(0.125-l)/0.125*0.1,clamp=v=>Math.max(0,Math.min(1,v))
                out={r:clamp(surface.r+(surface.r-text.r)*deeper),g:clamp(surface.g+(surface.g-text.g)*deeper),b:clamp(surface.b+(surface.b-text.b)*deeper)}
            }else out=mix(surface,text,Math.min(1,(l-0.125)/0.745))
        }else{
            let h=max===c.r?((c.g-c.b)/d)%6:max===c.g?(c.b-c.r)/d+2:(c.r-c.g)/d+4
            h=(h<0?h+6:h)*60
            const family=h<20 || h>=330?"danger":h<70?"attention":h<170?"success":"accent"
            const token=rgbOf(colours[family])
            out=l<0.42?mix(rgbOf(colours.surface),token,Math.min(0.6,0.35+(0.42-l)*0.5)):token
        }
        const made=Qt.rgba(out.r,out.g,out.b,alpha)
        cache[key]=made
        return made
    }
    function turned(l){
        for(let i=1;i<curve.length;i++){
            const a=curve[i-1],b=curve[i]
            if(l<=b[0])return a[1]+(l-a[0])/(b[0]-a[0])*(b[1]-a[1])
        }
        return curve[curve.length-1][1]
    }
    /// The colour to draw for one chosen for the dark look: itself in dark, its light counterpart in
    /// light. Takes #rrggbb or #aarrggbb.
    function color(dark){
        if(custom)return themed(dark)
        if(!isLight)return dark
        const key=String(dark).toLowerCase()
        if(lightChoices[key]!==undefined)return lightChoices[key]
        if(cache[key]!==undefined)return cache[key]
        const hex=key.replace("#","")
        if(!/^([0-9a-f]{6}|[0-9a-f]{8})$/.test(hex))return dark
        const alpha=hex.length===8?parseInt(hex.substring(0,2),16)/255:1,rgb=hex.substring(hex.length-6)
        const r=parseInt(rgb.substring(0,2),16)/255,g=parseInt(rgb.substring(2,4),16)/255,b=parseInt(rgb.substring(4,6),16)/255
        const max=Math.max(r,g,b),min=Math.min(r,g,b),l=(max+min)/2,d=max-min
        let h=0,s=0
        if(d>0){
            s=d/(1-Math.abs(2*l-1))
            h=max===r?((g-b)/d)%6:max===g?(b-r)/d+2:(r-g)/d+4
            h=(h<0?h+6:h)/6
        }
        const made=Qt.hsla(h,s,turned(l),alpha)
        cache[key]=made
        return made
    }
}
