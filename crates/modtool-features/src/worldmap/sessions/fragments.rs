//! The assets of a new session.

use modtool_core::modop_type::{ADD, ADD_NEXT_SIBLING, REPLACE};

use super::*;

/// A session reference used for the `SessionSwitch` list and comments.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionPeer {
    /// Session GUID.
    pub guid: String,
    /// Display name (`TEXTFORID`).
    pub name: String,
}

/// A known existing session used for `TransferData` durations/directions.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TransferPeer {
    /// Session GUID.
    pub guid: String,
    /// Display name.
    pub name: String,
    /// Dummy world X text.
    pub x: String,
    /// Dummy world Z text.
    pub z: String,
}

impl TransferPeer {
    /// Numeric X/Z coordinates.
    pub fn coordinates(&self) -> Result<(f64, f64), WorldMapError> {
        let x = parse_coordinate(&self.x, &format!("session {} x", self.guid))?;
        let z = parse_coordinate(&self.z, &format!("session {} z", self.guid))?;
        Ok((x, z))
    }
}

pub(super) fn modop_session_switch(peer: &SessionPeer) -> String {
    format!(
        "<ModOp Type=\"{}\" GUID=\"{SESSION_SWITCH_ANCHOR_GUID}\" Path=\"//RouteAlchemy/SessionSwitch\">\n\
         <Item>\n\
         <!-- {} -->\n\
         <LeavingSession>{}</LeavingSession>\n\
         <LoadedGood>{SESSION_SWITCH_LOADED_GOOD}</LoadedGood>\n\
         <UpgradedGood>{SESSION_SWITCH_UPGRADED_GOOD}</UpgradedGood>\n\
         </Item>\n\
         </ModOp>\n",
        ADD,
        comment_text(&peer.name),
        escape_xml_text(&peer.guid)
    )
}

/// The "Shrink Crown Falls" replacement ModOp (`Trelawney`, source 77258–77282
/// and 77595–77615).
pub(in crate::worldmap) fn modop_trelawney() -> String {
    format!(
        "<ModOp Type=\"{}\" GUID=\"{MAP_TEMPLATE_ANCHOR_GUID}\" Path=\"/\">\n\
         <Asset>\n\
         <Template>MapTemplate</Template>\n\
         <Values>\n\
         <Standard>\n\
         <GUID>{MAP_TEMPLATE_ANCHOR_GUID}</GUID>\n\
         <Name>moderate_c_01</Name>\n\
         </Standard>\n\
         <MapTemplate>\n\
         <IslandSize>Large</IslandSize>\n\
         <TemplateFilename>mods/[Sessions] ModTool/data/dlc01/sessions/maps/sunken_treasures/moderate_continental_01/moderate_c_01.a7t</TemplateFilename>\n\
         <TemplateSize>Large</TemplateSize>\n\
         <TemplateRegion>Moderate</TemplateRegion>\n\
         <TemplateMapType>Archipelago</TemplateMapType>\n\
         <TemplateSubRegion>SecondaryRegion</TemplateSubRegion>\n\
         <FixedPreplacedParticipants>\n\
         <Item>\n\
         <ParticipantID>Third_party_06_Nate</ParticipantID>\n\
         </Item>\n\
         <Item>\n\
         <ParticipantID>Third_party_09_Vasco_Silva</ParticipantID>\n\
         </Item>\n\
         </FixedPreplacedParticipants>\n\
         </MapTemplate>\n\
         </Values>\n\
         </Asset>\n\
         </ModOp>\n",
        REPLACE
    )
}

fn transfer_item(peer_guid: &str, comment: &str, duration: i64, direction: &str) -> String {
    format!(
        "<Item>\n\
         <!-- {} -->\n\
         <Session>{}</Session>\n\
         <Duration>{duration}</Duration>\n\
         <Direction>{direction}</Direction>\n\
         </Item>\n",
        comment_text(comment),
        escape_xml_text(peer_guid)
    )
}

fn icon_asset_fragment(anchor: &str, guid: &str, name: &str, icon_filename: &str) -> String {
    format!(
        "<ModOp Type=\"{}\" GUID=\"{anchor}\">\n\
         <Asset>\n\
         <Template>Icon</Template>\n\
         <Values>\n\
         <Standard>\n\
         <GUID>{}</GUID>\n\
         <Name>{}</Name>\n\
         <IconFilename>{}</IconFilename>\n\
         </Standard>\n\
         </Values>\n\
         </Asset>\n\
         </ModOp>\n",
        ADD_NEXT_SIBLING,
        escape_xml_text(guid),
        escape_xml_text(name),
        escape_xml_text(icon_filename)
    )
}

/// Build the asset ModOps appended by `CREATESESSION` (source 77552–77849).
#[allow(clippy::too_many_arguments)]
pub(super) fn build_session_fragments(
    request: &CreateSessionRequest<'_>,
    session_guid: &str,
    clean_name: &str,
    guid_template: &str,
    guid_trading_background: &str,
    guid_trading_icon: &str,
    guid_worldmap_background: &str,
    guid_keymap: &str,
    transfer_items_new_session: &[(TransferPeer, i64)],
    peer_transfer_entries: &[(TransferPeer, i64)],
) -> String {
    let session_name = request.session_name;
    let region = request.region;
    let mut fragments = String::new();

    // 1. Session switch list: all custom sessions (including the new one).
    for peer in request.custom_sessions {
        fragments.push_str(&modop_session_switch(peer));
    }

    // 2. Optional Crown Falls replacement.
    if request.replace_trelawney {
        fragments.push_str(&modop_trelawney());
    }

    // 3. Session asset.
    let mut transfer_data = String::new();
    for (peer, duration) in transfer_items_new_session {
        let (peer_x, peer_z) = peer.coordinates().unwrap_or((0.0, 0.0));
        let direction = get_direction(request.world_x, peer_x, request.world_z, peer_z);
        transfer_data.push_str(&transfer_item(&peer.guid, &peer.name, *duration, direction));
    }
    let region_node = match region.region_asset_guid() {
        Some(guid) => format!("<Region>{guid}</Region>\n"),
        None => String::new(),
    };
    let session_asset = format!(
        "<ModOp Type=\"{}\" GUID=\"{SESSION_ANCHOR_GUID}\">\n\
         <Asset>\n\
         <Template>{}</Template>\n\
         <Values>\n\
         <Standard>\n\
         <GUID>{}</GUID>\n\
         <Name>{SESSION_STANDARD_NAME}</Name>\n\
         <IconFilename>data/modgraphics/{}.png</IconFilename>\n\
         </Standard>\n\
         <Session>\n\
         <MapTemplate>{}</MapTemplate>\n\
         <CameraLoopSequence1>{CAMERA_LOOP_SEQUENCE_1}</CameraLoopSequence1>\n\
         <CameraLoopSequence2>{CAMERA_LOOP_SEQUENCE_2}</CameraLoopSequence2>\n\
         <AllowAdvancedCameraSettings>1</AllowAdvancedCameraSettings>\n\
         {region_node}<TransferData>\n\
         {transfer_data}</TransferData>\n\
         <SpawnStartShipAndKontor>0</SpawnStartShipAndKontor>\n\
         <SecondPartiesMaySettleHere>1</SecondPartiesMaySettleHere>\n\
         <WorldMapCardBackground>{guid_worldmap_background}</WorldMapCardBackground>\n\
         <WorldMapAsset>{}</WorldMapAsset>\n\
         <SecondPartyReferenceUnlock>{SECOND_PARTY_REFERENCE_UNLOCK}</SecondPartyReferenceUnlock>\n\
         <SecondPartyForceFollowPlayer>1</SecondPartyForceFollowPlayer>\n\
         <SecondPartyMotivation>\n\
         <TargetPopulation>{SECOND_PARTY_POPULATION}</TargetPopulation>\n\
         <TargetAmount>{SECOND_PARTY_AMOUNT}</TargetAmount>\n\
         </SecondPartyMotivation>\n\
         </Session>\n\
         <Text>\n\
         <LocaText>\n\
         <English>\n\
         <Text>{}</Text>\n\
         <Status>Exported</Status>\n\
         <ExportCount>2</ExportCount>\n\
         </English>\n\
         </LocaText>\n\
         </Text>\n\
         <Locked>\n\
         <DefaultLockedState>0</DefaultLockedState>\n\
         </Locked>\n\
         <WorldMapSound>\n\
         <UIClickEvent>{WORLD_MAP_SOUND_EVENT}</UIClickEvent>\n\
         </WorldMapSound>\n\
         </Values>\n\
         <ModTool>\n\
         <UsedGUIDs>{guid_template};{guid_trading_background};{guid_trading_icon};{guid_worldmap_background};{guid_keymap}</UsedGUIDs>\n\
         </ModTool>\n\
         </Asset>\n\
         </ModOp>\n",
        ADD_NEXT_SIBLING,
        region.template_name(),
        escape_xml_text(session_guid),
        escape_xml_text(clean_name),
        escape_xml_text(guid_template),
        escape_xml_text(region.world_map_asset()),
        escape_xml_text(clean_name),
    );
    fragments.push_str(&session_asset);

    // 4. Coop session icon notification item.
    fragments.push_str(&format!(
        "<ModOp Type=\"{}\" GUID=\"500927\" Path=\"/Values/SideNotificationsArchive/CoopSessionIcons\">\n\
         <Item>\n\
         <Session>{}</Session>\n\
         <Icon>data/ui/2kimages/main/icons/icon_session_{}.png</Icon>\n\
         </Item>\n\
         </ModOp>\n",
        ADD,
        escape_xml_text(session_guid),
        escape_xml_text(clean_name)
    ));

    // 5–7. The three icon assets.
    fragments.push_str(&icon_asset_fragment(
        "501683",
        guid_trading_background,
        &format!("{session_name} Background"),
        &format!("data/modgraphics/session_btn_{clean_name}.png"),
    ));
    fragments.push_str(&icon_asset_fragment(
        "501342",
        guid_trading_icon,
        &format!("{session_name} Icon"),
        &format!("data/modgraphics/{clean_name}.png"),
    ));
    fragments.push_str(&icon_asset_fragment(
        "500875",
        guid_worldmap_background,
        &format!("{session_name} Background"),
        &format!("data/modgraphics/bg_worldcard_{clean_name}.png"),
    ));

    // 8. Session list entry.
    fragments.push_str(&format!(
        "<ModOp Type=\"{}\" GUID=\"501680\" Path=\"/Values/SessionScene/SessionList\">\n\
         <Item>\n\
         <Session>{}</Session>\n\
         <Icon>{guid_trading_icon}</Icon>\n\
         <Text>{guid_keymap}</Text>\n\
         <Background>{guid_trading_background}</Background>\n\
         </Item>\n\
         </ModOp>\n",
        ADD,
        escape_xml_text(session_guid)
    ));

    // 9. World-map release list.
    fragments.push_str(&format!(
        "<ModOp Type=\"{}\" GUID=\"180036\" Path=\"/Values/WorldMap/ReleaseSessions\">\n\
         <Item>\n\
         <Session>{}</Session>\n\
         </Item>\n\
         </ModOp>\n",
        ADD,
        escape_xml_text(session_guid)
    ));

    // 10. TransferData item in every other known session (direction to the new
    //     session). The comment is the new session's name (fix, source 77746
    //     used the peer's name).
    for (peer, duration) in peer_transfer_entries {
        let (peer_x, peer_z) = peer.coordinates().unwrap_or((0.0, 0.0));
        let direction = get_direction(peer_x, request.world_x, peer_z, request.world_z);
        fragments.push_str(&format!(
            "<ModOp Type=\"{}\" GUID=\"{}\" Path=\"/Values/Session/TransferData\">\n\
             {}</ModOp>\n",
            ADD,
            escape_xml_text(&peer.guid),
            transfer_item(session_guid, session_name, *duration, direction)
        ));
    }

    // 11. MapTemplate asset.
    let mut participants = String::new();
    for (index, trader) in SESSION_TRADERS.iter().enumerate() {
        if request.traders.get(index).copied().unwrap_or(false) {
            participants.push_str(&format!(
                "<Item>\n<ParticipantID>{}</ParticipantID>\n</Item>\n",
                trader.id
            ));
        }
    }
    fragments.push_str(&format!(
        "<ModOp Type=\"{}\" GUID=\"{MAP_TEMPLATE_ANCHOR_GUID}\">\n\
         <Asset>\n\
         <Template>MapTemplate</Template>\n\
         <Values>\n\
         <Standard>\n\
         <GUID>{}</GUID>\n\
         <Name>{}</Name>\n\
         </Standard>\n\
         <MapTemplate>\n\
         <IslandSize>Large</IslandSize>\n\
         <TemplateFilename>mods/[Sessions] ModTool/data/sessions/maps/{}/{}.a7t</TemplateFilename>\n\
         <TemplateSize>Large</TemplateSize>\n\
         <TemplateRegion>{}</TemplateRegion>\n\
         <TemplateMapType>Corners</TemplateMapType>\n\
         <FixedPreplacedParticipants>\n\
         {participants}</FixedPreplacedParticipants>\n\
         </MapTemplate>\n\
         </Values>\n\
         </Asset>\n\
         </ModOp>\n",
        ADD_NEXT_SIBLING,
        escape_xml_text(guid_template),
        escape_xml_text(clean_name),
        escape_xml_text(clean_name),
        escape_xml_text(clean_name),
        escape_xml_text(region.dir_name()),
    ));

    // 12. Key binding.
    fragments.push_str(&format!(
        "<ModOp Type=\"{}\" GUID=\"2001271\" Path=\"/Values/GUIConfig/KeyBindings\">\n\
         <Item>\n\
         <DefaultKey>{}</DefaultKey>\n\
         <Command>{KEY_BINDING_COMMAND_PREFIX}({})</Command>\n\
         <Text>{guid_keymap}</Text>\n\
         <Active>Session;WorldMap</Active>\n\
         <Identifier>{}</Identifier>\n\
         </Item>\n\
         </ModOp>\n",
        ADD,
        escape_xml_text(request.keyboard_shortcut),
        escape_xml_text(session_guid),
        escape_xml_text(session_guid)
    ));
    fragments
}
