package com.lx04.airplay;

/**
 * The fixed XML of the DLNA renderer: the device description and the three service descriptions
 * (SCPD) control points read before they cast. Written out from compact tables.
 */
final class DlnaXml {
    static final String AVT = "urn:schemas-upnp-org:service:AVTransport:1";
    static final String RCS = "urn:schemas-upnp-org:service:RenderingControl:1";
    static final String CMS = "urn:schemas-upnp-org:service:ConnectionManager:1";
    static final String DEVICE = "urn:schemas-upnp-org:device:MediaRenderer:1";

    /** What the speaker plays: audio over HTTP (the sinks control points match their files against). */
    static final String SINK = join(new String[]{
            "http-get:*:audio/mpeg:*", "http-get:*:audio/mp3:*", "http-get:*:audio/x-mpeg:*",
            "http-get:*:audio/flac:*", "http-get:*:audio/x-flac:*", "http-get:*:audio/mp4:*",
            "http-get:*:audio/x-m4a:*", "http-get:*:audio/m4a:*", "http-get:*:audio/aac:*",
            "http-get:*:audio/x-aac:*", "http-get:*:audio/wav:*", "http-get:*:audio/x-wav:*",
            "http-get:*:audio/L16;rate=44100;channels=2:*", "http-get:*:audio/L16;rate=48000;channels=2:*",
            "http-get:*:audio/ogg:*", "http-get:*:audio/x-ogg:*", "http-get:*:application/ogg:*",
            "http-get:*:audio/x-ms-wma:*", "http-get:*:audio/ape:*", "http-get:*:audio/x-ape:*",
            "http-get:*:application/octet-stream:*", "http-get:*:audio/*:*",
    });

    private DlnaXml() {
    }

    private static String join(String[] a) {
        StringBuilder b = new StringBuilder();
        for (String s : a) {
            if (b.length() > 0) {
                b.append(',');
            }
            b.append(s);
        }
        return b.toString();
    }

    static String esc(String s) {
        if (s == null) {
            return "";
        }
        StringBuilder b = new StringBuilder(s.length() + 16);
        for (int i = 0; i < s.length(); i++) {
            char c = s.charAt(i);
            switch (c) {
                case '&':
                    b.append("&amp;");
                    break;
                case '<':
                    b.append("&lt;");
                    break;
                case '>':
                    b.append("&gt;");
                    break;
                case '"':
                    b.append("&quot;");
                    break;
                case '\'':
                    b.append("&apos;");
                    break;
                default:
                    b.append(c);
            }
        }
        return b.toString();
    }

    static String device(String name, String udn) {
        return "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n"
                + "<root xmlns=\"urn:schemas-upnp-org:device-1-0\" xmlns:dlna=\"urn:schemas-dlna-org:device-1-0\">"
                + "<specVersion><major>1</major><minor>0</minor></specVersion>"
                + "<device>"
                + "<deviceType>" + DEVICE + "</deviceType>"
                + "<dlna:X_DLNADOC>DMR-1.50</dlna:X_DLNADOC>"
                + "<friendlyName>" + esc(name) + "</friendlyName>"
                + "<manufacturer>LX04</manufacturer>"
                + "<modelDescription>LX04 Speaker</modelDescription>"
                + "<modelName>LX04</modelName>"
                + "<modelNumber>1.0</modelNumber>"
                + "<UDN>" + udn + "</UDN>"
                + "<serviceList>"
                + service(AVT, "AVTransport")
                + service(RCS, "RenderingControl")
                + service(CMS, "ConnectionManager")
                + "</serviceList>"
                + "</device></root>";
    }

    private static String service(String type, String id) {
        return "<service><serviceType>" + type + "</serviceType>"
                + "<serviceId>urn:upnp-org:serviceId:" + id + "</serviceId>"
                + "<SCPDURL>/dlna/" + id + ".xml</SCPDURL>"
                + "<controlURL>/dlna/" + id + "/control</controlURL>"
                + "<eventSubURL>/dlna/" + id + "/event</eventSubURL></service>";
    }

    // ---- SCPD: actions as "Name|in:Arg:Var,out:Arg:Var", variables as "name|type|events|allowed,..."

    static final String AVT_SCPD = scpd(new String[]{
            "SetAVTransportURI|in:InstanceID:A_ARG_TYPE_InstanceID,in:CurrentURI:AVTransportURI,in:CurrentURIMetaData:AVTransportURIMetaData",
            "SetNextAVTransportURI|in:InstanceID:A_ARG_TYPE_InstanceID,in:NextURI:NextAVTransportURI,in:NextURIMetaData:NextAVTransportURIMetaData",
            "GetMediaInfo|in:InstanceID:A_ARG_TYPE_InstanceID,out:NrTracks:NumberOfTracks,out:MediaDuration:CurrentMediaDuration,"
                    + "out:CurrentURI:AVTransportURI,out:CurrentURIMetaData:AVTransportURIMetaData,out:NextURI:NextAVTransportURI,"
                    + "out:NextURIMetaData:NextAVTransportURIMetaData,out:PlayMedium:PlaybackStorageMedium,"
                    + "out:RecordMedium:RecordStorageMedium,out:WriteStatus:RecordMediumWriteStatus",
            "GetTransportInfo|in:InstanceID:A_ARG_TYPE_InstanceID,out:CurrentTransportState:TransportState,"
                    + "out:CurrentTransportStatus:TransportStatus,out:CurrentSpeed:TransportPlaySpeed",
            "GetPositionInfo|in:InstanceID:A_ARG_TYPE_InstanceID,out:Track:CurrentTrack,out:TrackDuration:CurrentTrackDuration,"
                    + "out:TrackMetaData:CurrentTrackMetaData,out:TrackURI:CurrentTrackURI,out:RelTime:RelativeTimePosition,"
                    + "out:AbsTime:AbsoluteTimePosition,out:RelCount:RelativeCounterPosition,out:AbsCount:AbsoluteCounterPosition",
            "GetDeviceCapabilities|in:InstanceID:A_ARG_TYPE_InstanceID,out:PlayMedia:PossiblePlaybackStorageMedia,"
                    + "out:RecMedia:PossibleRecordStorageMedia,out:RecQualityModes:PossibleRecordQualityModes",
            "GetTransportSettings|in:InstanceID:A_ARG_TYPE_InstanceID,out:PlayMode:CurrentPlayMode,out:RecQualityMode:CurrentRecordQualityMode",
            "Stop|in:InstanceID:A_ARG_TYPE_InstanceID",
            "Play|in:InstanceID:A_ARG_TYPE_InstanceID,in:Speed:TransportPlaySpeed",
            "Pause|in:InstanceID:A_ARG_TYPE_InstanceID",
            "Seek|in:InstanceID:A_ARG_TYPE_InstanceID,in:Unit:A_ARG_TYPE_SeekMode,in:Target:A_ARG_TYPE_SeekTarget",
            "Next|in:InstanceID:A_ARG_TYPE_InstanceID",
            "Previous|in:InstanceID:A_ARG_TYPE_InstanceID",
            "SetPlayMode|in:InstanceID:A_ARG_TYPE_InstanceID,in:NewPlayMode:CurrentPlayMode",
            "GetCurrentTransportActions|in:InstanceID:A_ARG_TYPE_InstanceID,out:Actions:CurrentTransportActions",
    }, new String[]{
            "TransportState|string|no|STOPPED,PLAYING,TRANSITIONING,PAUSED_PLAYBACK,NO_MEDIA_PRESENT",
            "TransportStatus|string|no|OK,ERROR_OCCURRED",
            "PlaybackStorageMedium|string|no|NONE,NETWORK",
            "RecordStorageMedium|string|no|NOT_IMPLEMENTED",
            "PossiblePlaybackStorageMedia|string|no|",
            "PossibleRecordStorageMedia|string|no|",
            "CurrentPlayMode|string|no|NORMAL,REPEAT_ONE,REPEAT_ALL,SHUFFLE",
            "TransportPlaySpeed|string|no|1",
            "RecordMediumWriteStatus|string|no|NOT_IMPLEMENTED",
            "CurrentRecordQualityMode|string|no|NOT_IMPLEMENTED",
            "PossibleRecordQualityModes|string|no|",
            "NumberOfTracks|ui4|no|",
            "CurrentTrack|ui4|no|",
            "CurrentTrackDuration|string|no|",
            "CurrentMediaDuration|string|no|",
            "CurrentTrackMetaData|string|no|",
            "CurrentTrackURI|string|no|",
            "AVTransportURI|string|no|",
            "AVTransportURIMetaData|string|no|",
            "NextAVTransportURI|string|no|",
            "NextAVTransportURIMetaData|string|no|",
            "RelativeTimePosition|string|no|",
            "AbsoluteTimePosition|string|no|",
            "RelativeCounterPosition|i4|no|",
            "AbsoluteCounterPosition|i4|no|",
            "CurrentTransportActions|string|no|",
            "LastChange|string|yes|",
            "A_ARG_TYPE_SeekMode|string|no|REL_TIME,ABS_TIME,TRACK_NR",
            "A_ARG_TYPE_SeekTarget|string|no|",
            "A_ARG_TYPE_InstanceID|ui4|no|",
    });

    static final String RCS_SCPD = scpd(new String[]{
            "ListPresets|in:InstanceID:A_ARG_TYPE_InstanceID,out:CurrentPresetNameList:PresetNameList",
            "SelectPreset|in:InstanceID:A_ARG_TYPE_InstanceID,in:PresetName:A_ARG_TYPE_PresetName",
            "GetMute|in:InstanceID:A_ARG_TYPE_InstanceID,in:Channel:A_ARG_TYPE_Channel,out:CurrentMute:Mute",
            "SetMute|in:InstanceID:A_ARG_TYPE_InstanceID,in:Channel:A_ARG_TYPE_Channel,in:DesiredMute:Mute",
            "GetVolume|in:InstanceID:A_ARG_TYPE_InstanceID,in:Channel:A_ARG_TYPE_Channel,out:CurrentVolume:Volume",
            "SetVolume|in:InstanceID:A_ARG_TYPE_InstanceID,in:Channel:A_ARG_TYPE_Channel,in:DesiredVolume:Volume",
    }, new String[]{
            "PresetNameList|string|no|",
            "LastChange|string|yes|",
            "Mute|boolean|no|",
            "Volume|ui2|no|range:0:100:1",
            "A_ARG_TYPE_Channel|string|no|Master",
            "A_ARG_TYPE_InstanceID|ui4|no|",
            "A_ARG_TYPE_PresetName|string|no|FactoryDefaults",
    });

    static final String CMS_SCPD = scpd(new String[]{
            "GetProtocolInfo|out:Source:SourceProtocolInfo,out:Sink:SinkProtocolInfo",
            "GetCurrentConnectionIDs|out:ConnectionIDs:CurrentConnectionIDs",
            "GetCurrentConnectionInfo|in:ConnectionID:A_ARG_TYPE_ConnectionID,out:RcsID:A_ARG_TYPE_RcsID,"
                    + "out:AVTransportID:A_ARG_TYPE_AVTransportID,out:ProtocolInfo:A_ARG_TYPE_ProtocolInfo,"
                    + "out:PeerConnectionManager:A_ARG_TYPE_ConnectionManager,out:PeerConnectionID:A_ARG_TYPE_ConnectionID,"
                    + "out:Direction:A_ARG_TYPE_Direction,out:Status:A_ARG_TYPE_ConnectionStatus",
    }, new String[]{
            "SourceProtocolInfo|string|yes|",
            "SinkProtocolInfo|string|yes|",
            "CurrentConnectionIDs|string|yes|",
            "A_ARG_TYPE_ConnectionStatus|string|no|OK,ContentFormatMismatch,InsufficientBandwidth,UnreliableChannel,Unknown",
            "A_ARG_TYPE_ConnectionManager|string|no|",
            "A_ARG_TYPE_Direction|string|no|Input,Output",
            "A_ARG_TYPE_ProtocolInfo|string|no|",
            "A_ARG_TYPE_ConnectionID|i4|no|",
            "A_ARG_TYPE_AVTransportID|i4|no|",
            "A_ARG_TYPE_RcsID|i4|no|",
    });

    private static String scpd(String[] actions, String[] vars) {
        StringBuilder b = new StringBuilder("<?xml version=\"1.0\" encoding=\"utf-8\"?>\n"
                + "<scpd xmlns=\"urn:schemas-upnp-org:service-1-0\">"
                + "<specVersion><major>1</major><minor>0</minor></specVersion><actionList>");
        for (String a : actions) {
            String[] p = a.split("\\|", -1);
            b.append("<action><name>").append(p[0]).append("</name>");
            if (p.length > 1 && !p[1].isEmpty()) {
                b.append("<argumentList>");
                for (String arg : p[1].split(",")) {
                    String[] q = arg.split(":");
                    b.append("<argument><name>").append(q[1]).append("</name><direction>").append(q[0])
                            .append("</direction><relatedStateVariable>").append(q[2])
                            .append("</relatedStateVariable></argument>");
                }
                b.append("</argumentList>");
            }
            b.append("</action>");
        }
        b.append("</actionList><serviceStateTable>");
        for (String v : vars) {
            String[] p = v.split("\\|", -1);
            b.append("<stateVariable sendEvents=\"").append(p[2]).append("\"><name>").append(p[0])
                    .append("</name><dataType>").append(p[1]).append("</dataType>");
            if (p[3].startsWith("range:")) {
                String[] r = p[3].split(":");
                b.append("<allowedValueRange><minimum>").append(r[1]).append("</minimum><maximum>").append(r[2])
                        .append("</maximum><step>").append(r[3]).append("</step></allowedValueRange>");
            } else if (!p[3].isEmpty()) {
                b.append("<allowedValueList>");
                for (String x : p[3].split(",")) {
                    b.append("<allowedValue>").append(x).append("</allowedValue>");
                }
                b.append("</allowedValueList>");
            }
            b.append("</stateVariable>");
        }
        b.append("</serviceStateTable></scpd>");
        return b.toString();
    }
}
