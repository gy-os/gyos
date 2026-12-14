import QtQuick 2.0;
import calamares.slideshow 1.0;

Presentation {
    id: presentation

    Rectangle {
        anchors.fill: parent
        z: -10
        color: "#0a0a0a"
    }

    function onActivate() {
        slideTimer.restart();
    }

    function onLeave() {
        slideTimer.stop();
    }

    Timer {
        id: slideTimer
        interval: 10000
        repeat: true
        running: false
        onTriggered: presentation.goToNextSlide()
    }

    Slide {
        Image {
            id: desktopArt
            source: "slide-desktop.svg"
            width: Math.min(parent.width * 0.82, 440)
            height: Math.min(parent.height * 0.56, 210)
            fillMode: Image.PreserveAspectFit
            anchors.horizontalCenter: parent.horizontalCenter
            anchors.top: parent.top
            anchors.topMargin: 12
        }
        Text {
            anchors.horizontalCenter: parent.horizontalCenter
            anchors.top: desktopArt.bottom
            anchors.topMargin: 16
            width: Math.min(parent.width - 24, 540)
            wrapMode: Text.WordWrap
            horizontalAlignment: Text.Center
            color: "#e9f1f8"
            font.pixelSize: 14
            text: qsTr("<b>Native Wayland Desktop</b><br/>GYos combines Debian Trixie with a responsive GTK4 shell, bottom taskbar, Start menu, quick settings, and notifications.")
        }
    }

    Slide {
        Image {
            id: appsArt
            source: "slide-apps.svg"
            width: Math.min(parent.width * 0.82, 440)
            height: Math.min(parent.height * 0.56, 210)
            fillMode: Image.PreserveAspectFit
            anchors.horizontalCenter: parent.horizontalCenter
            anchors.top: parent.top
            anchors.topMargin: 12
        }
        Text {
            anchors.horizontalCenter: parent.horizontalCenter
            anchors.top: appsArt.bottom
            anchors.topMargin: 16
            width: Math.min(parent.width - 24, 540)
            wrapMode: Text.WordWrap
            horizontalAlignment: Text.Center
            color: "#e9f1f8"
            font.pixelSize: 14
            text: qsTr("<b>Essential System Applications</b><br/>Includes Software, Software Updater, Settings, Files, Text Editor, Image Viewer, System Monitor, Foot Terminal, and Xarchiver with light, dark, and high-contrast themes.")
        }
    }

    Slide {
        Image {
            id: readyArt
            source: "slide-ready.svg"
            width: Math.min(parent.width * 0.82, 440)
            height: Math.min(parent.height * 0.56, 210)
            fillMode: Image.PreserveAspectFit
            anchors.horizontalCenter: parent.horizontalCenter
            anchors.top: parent.top
            anchors.topMargin: 12
        }
        Text {
            anchors.horizontalCenter: parent.horizontalCenter
            anchors.top: readyArt.bottom
            anchors.topMargin: 16
            width: Math.min(parent.width - 24, 540)
            wrapMode: Text.WordWrap
            horizontalAlignment: Text.Center
            color: "#e9f1f8"
            font.pixelSize: 14
            text: qsTr("<b>Clean Debian Trixie Foundation</b><br/>Stateful nftables firewall, zero telemetry, and standard APT/Flatpak software management. Once installation finishes, reboot into your personal GYos account.")
        }
    }
}
