import QtQuick

// The only permanent marks are on this canvas. The Loader discards it, the swing and
// all the loose glass together when the effect ends.
Item {
    id: glass
    required property bool still
    signal hit(string sound)
    clip: true
    property int strikes: 0
    property var hits: []
    property real aimX: width / 2
    property real aimY: height / 2
    property real contactX: 0
    property real contactY: 0
    property bool pending: false
    property real angle: 24
    readonly property int power: hits.length ? hits[hits.length - 1].power : 0
    readonly property int loose: pieces.activeCount

    function strike(x, y) {
        // A quick second strike must not cancel the first one.
        swing.stop()
        if (pending) land()
        strikes++
        aimX = contactX = x
        aimY = contactY = y
        pending = true
        if (still) land()
        else swing.start()
    }

    function land() {
        pending = false
        const x = contactX, y = contactY
        let force = 1
        for (const h of hits) {
            const dx = h.x * width - x, dy = h.y * height - y
            if (dx * dx + dy * dy < 90 * 90) force++
            if (force === 4) break
        }
        // Save just the positions and seeds, so resizing can redraw the same fractures.
        const next = hits.slice(-39)
        next.push({x:x / width, y:y / height, power:force, seed:1 + Math.floor(Math.random() * 2147483646)})
        hits = next
        cracks.requestPaint()
        hit(force === 1 ? "thump" : force === 2 ? "crack" : "shatter")
        if (!still) {
            pieces.scatter(x, y, force)
            flash.x = x - flash.width / 2
            flash.y = y - flash.height / 2
            flare.restart()
        }
    }

    SequentialAnimation {
        id: swing
        NumberAnimation { target: glass; property: "angle"; to: 49; duration: 65; easing.type: Easing.OutQuad }
        NumberAnimation { target: glass; property: "angle"; to: 0; duration: 62; easing.type: Easing.InQuad }
        ScriptAction { script: glass.land() }
        NumberAnimation { target: glass; property: "angle"; to: 29; duration: 120; easing.type: Easing.OutCubic }
        NumberAnimation { target: glass; property: "angle"; to: 24; duration: 85; easing.type: Easing.InOutSine }
    }

    // Repaint only on impact or resize. Each crack has a dark lip and a thinner
    // highlight, so it reads against both dark terminals and bright documents.
    Rectangle { anchors.fill: parent; color: "#1708182c" }
    Canvas {
        id: cracks
        anchors.fill: parent
        antialiasing: true
        property int lastSeed: 0
        onCanvasSizeChanged: { lastSeed = 0; requestPaint() }
        onAvailableChanged: if (available) { lastSeed = 0; requestPaint() }
        onPaint: {
            const c = getContext("2d")
            const list = glass.hits
            const start = list.findIndex(h => h.seed === lastSeed) + 1
            if (!start) c.reset()
            c.lineJoin = "round"
            c.lineCap = "round"
            for (let i = start; i < list.length; ++i) {
                const mark = list[i]
                c.save()
                c.translate(mark.x * width, mark.y * height)
                fracture(c, mark)
                c.restore()
                lastSeed = mark.seed
            }
        }

        function fracture(c, mark) {
            let seed = mark.seed
            function rand() {
                seed ^= seed << 13
                seed ^= seed >>> 17
                seed ^= seed << 5
                return (seed >>> 0) / 4294967296
            }
            function line(a, b) {
                c.moveTo(a.x, a.y)
                c.lineTo(b.x, b.y)
            }
            function point(r, angle) {
                return {x:r * Math.cos(angle), y:r * Math.sin(angle)}
            }
            function stroke(shade, size) {
                c.strokeStyle = shade
                c.lineWidth = size
                c.stroke()
            }
            function face(a, b, d, shade) {
                c.beginPath()
                line(a, b)
                c.lineTo(d.x, d.y)
                c.closePath()
                c.fillStyle = shade
                c.fill()
            }

            // Irregular rays share vertices with partial rings of glass. Only a
            // few long splits escape the star, ending in thinner, forked tips.
            const power = mark.power, rays = [], count = 13 + Math.floor(5 * rand())
            const spin = rand() * Math.PI * 2
            const scale = Math.min(1.45, Math.max(0.82, Math.min(width, height) / 850))
            const pit = 4 + (power - 1) * 12
            const radii = [pit, pit + 9, pit + 24, pit + 48, pit + 88, pit + 148, pit + 212, pit + 323]
            for (let i = 0; i < count; ++i) {
                const ray = []
                let angle = spin + (i + rand() * 0.56) * 2 * Math.PI / count
                const length = 4 + Math.floor(rand() * 4) + (i % 4 === 0 ? 1 : 0)
                for (let j = 0; j < length; ++j) {
                    const distance = radii[j] * (0.76 + rand() * 0.44) * scale
                    angle += (rand() - 0.5) * 0.19
                    ray.push(point(distance, angle))
                }
                rays.push(ray)
            }

            const branches = [], links = []
            for (let i = 0; i < count; ++i) {
                const ray = rays[i], side = rays[(i + 1) % count]
                for (let j = 1; j < ray.length; ++j) {
                    const a = ray[j - 1], b = ray[j]
                    const dx = b.x - a.x, dy = b.y - a.y
                    const bend = (rand() - 0.5) * 0.26
                    const mid = {x:a.x + dx * 0.56 - dy * bend, y:a.y + dy * 0.56 + dx * bend}
                    branches.push([a, mid, b, j])
                    if (j >= 3 && rand() < 0.56) {
                        const turn = (rand() < 0.5 ? -1 : 1) * (0.24 + rand() * 0.52)
                        const tip = {x:mid.x + dx * 0.72 - dy * turn, y:mid.y + dy * 0.72 + dx * turn}
                        branches.push([mid, tip, {x:tip.x + dx * rand(), y:tip.y + dy * rand()}, 7])
                    }
                    if (j >= side.length || j > 4 || rand() > 1.04 - j * 0.21) continue
                    const across = side[j]
                    const join = {x:(b.x + across.x) * 0.45, y:(b.y + across.y) * 0.45}
                    links.push([b, join, across])
                    const alpha = (0.05 + rand() * 0.32) / j
                    face(a, b, across, "rgba(166,219,255," + alpha + ")")
                    face(a, across, side[j - 1], "rgba(0,11,26," + (alpha + 0.04) + ")")
                }
            }
            c.beginPath()
            for (const link of links) {
                line(link[0], link[1])
                c.lineTo(link[2].x, link[2].y)
            }
            stroke("rgba(0,9,24,0.74)", 2.2)
            stroke("rgba(206,239,255,0.78)", 0.85)
            for (let layer = 0; layer < 3; ++layer) {
                c.beginPath()
                for (const branch of branches) {
                    if ((branch[3] < 3 ? 0 : branch[3] < 5 ? 1 : 2) !== layer) continue
                    line(branch[0], branch[1])
                    c.lineTo(branch[2].x, branch[2].y)
                }
                stroke("rgba(0,6,14,0.78)", [3.2, 2.2, 1.5][layer])
                stroke(["#eefbff", "rgba(205,235,255,0.90)", "rgba(186,222,247,0.64)"][layer],
                       [1.55, 1.05, 0.72][layer])
            }

            // Crushed edges catch the light. Successive blows knock a larger,
            // uneven hole out of the centre and leave facets around its rim.
            c.beginPath()
            c.moveTo(rays[0][0].x, rays[0][0].y)
            for (const ray of rays) c.lineTo(ray[0].x, ray[0].y)
            c.closePath()
            c.fillStyle = "#03060d"
            c.fill()
            stroke("#d4eeff", 1.8)
            for (let i = 0; i < count; ++i) {
                const a = rays[i][0], b = rays[(i + 1) % count][0]
                face(a, b, rays[i][1], a.y > 0 ? "#b9d7e9" : "#465a72")
                face(a, b, {x:b.x * 0.86, y:b.y * 0.86}, rand() > 0.5 ? "#eafaff" : "#324259")
            }
            c.beginPath()
            for (let n = 0; n < 80; ++n) {
                const angle = rand() * Math.PI * 2
                const r = scale * (pit + Math.pow(rand(), 2) * 65)
                line(point(r, angle), point(r + rand() * 4, angle + 0.03))
            }
            stroke("rgba(236,251,255,0.78)", 1.1)
        }
    }

    Rectangle {
        id: flash
        width: 90; height: 90; radius: 45; opacity: 0
        color: "#45e2faff"; border.color: "#d3f8ff"; border.width: 2
        ParallelAnimation {
            id: flare
            NumberAnimation { target: flash; property: "scale"; from: 0.14; to: 1.7; duration: 165; easing.type: Easing.OutQuad }
            NumberAnimation { target: flash; property: "opacity"; from: 0.92; to: 0; duration: 165 }
        }
    }

    // A bounded pool of shards. Only their transforms change while they fly.
    Repeater {
        id: pieces
        model: glass.still ? 0 : 64
        property int next: 0
        property int activeCount: 0
        function scatter(x, y, force) {
            for (let i = 0; i < 10 + 5 * force; ++i) {
                itemAt(next).launch(x, y, force)
                next = (next + 1) % count
            }
        }
        delegate: Image {
            id: chip
            source: "qrc:/linxterm/glass-shard.svg"
            sourceSize.width: 56; sourceSize.height: 84
            visible: flight.running
            property real time: 0
            property real startX: 0
            property real startY: 0
            property real vx: 0
            property real vy: 0
            property real spin: 0
            property real twist: 0
            function launch(x, y, force) {
                flight.stop()
                time = 0
                startX = x; startY = y
                vx = (Math.random() - 0.5) * (550 + 85 * force)
                vy = 140 - Math.random() * (540 + force * 52)
                spin = (Math.random() - 0.5) * 1540
                twist = 7 + Math.random() * 14
                height = 4 + Math.pow(Math.random(), 2) * (12 + force * 9)
                width = height * (0.28 + Math.random() * 0.52)
                flight.start()
            }
            x: startX - width / 2 + vx * time
            y: startY - height / 2 + vy * time + 1050 * time * time
            rotation: time * spin
            transform: Scale { origin.x: chip.width / 2; xScale: Math.cos(chip.time * chip.twist) }
            opacity: Math.min(1, Math.max(0, (1.4 - time) * 3))
            NumberAnimation {
                id: flight
                target: chip; property: "time"; from: 0; to: 1.4; duration: 1400
                onRunningChanged: pieces.activeCount += running ? 1 : -1
            }
        }
    }

    // Keep the point of impact fixed through the downswing. Turn the tool inward
    // at the right and bottom edges so the grip stays inside the window.
    Item {
        id: tool
        x: glass.pending ? glass.contactX : glass.aimX
        y: glass.pending ? glass.contactY : glass.aimY
        readonly property bool nearBottom: y > glass.height - 152
        // Bring the raised head in from the edge. It must still hit the exact
        // pointer location at contact (zero degrees).
        readonly property real inset: Math.max(0, 48 - (nearBottom ? glass.height - y : y))
        transform: Scale {
            xScale: tool.x > glass.width - 160 ? -1 : 1
            yScale: tool.nearBottom ? -1 : 1
        }
        Rectangle {
            x: -7; y: -7; width: 14; height: 14; radius: 7
            color: "#50112636"; border.color: "#d9f3ff"; border.width: 1
            Rectangle { anchors.centerIn: parent; width: 4; height: 4; radius: 2; color: "#ffba44" }
        }
        Image {
            x: -8; y: -44 + tool.inset * Math.min(1, glass.angle / 24)
            source: "qrc:/linxterm/hammer.svg"
            sourceSize.width: 360; sourceSize.height: 440
            width: 180; height: 220
            transform: [
                Rotation { origin.x: 77; origin.y: 169; angle: glass.angle },
                Scale { origin.x: 8; origin.y: 44; xScale: 0.8; yScale: 0.8 }
            ]
        }
    }
}
