use super::*;

fn sample_player(id: &str, title: &str, art: &str, pos: f64) -> MprisPlayerState {
    MprisPlayerState {
        id: id.into(),
        identity: id.into(),
        desktop_entry: id.into(),
        title: title.into(),
        artist: "Artist".into(),
        album: "Album".into(),
        art_url: art.into(),
        position_secs: pos,
        length_secs: 200.0,
        volume: 0.8,
        is_playing: true,
        can_seek: true,
        shuffle: false,
        loop_status: LoopStatus::None,
    }
}

#[test]
fn lrc_parsing_and_timestamp_lookup() {
    let raw = "\
[ar:Test Artist]
[ti:Test Track]
[00:10.00]First line
[00:25.500][01:05.00]Repeated chorus
[00:40.25]Verse two
";
    let lrc = LrcLyrics::parse(raw);
    assert_eq!(lrc.lines.len(), 4);
    assert_eq!(lrc.active_index(5.0), None);
    assert_eq!(lrc.active_index(10.0), Some(0));
    assert_eq!(lrc.active_index(26.0), Some(1));
    assert_eq!(lrc.lines[1].text, "Repeated chorus");
    assert_eq!(lrc.active_index(45.0), Some(2));
    assert_eq!(lrc.active_index(70.0), Some(3));
    assert_eq!(lrc.lines[3].text, "Repeated chorus");
}

#[test]
fn duplicate_player_filtering_prefers_art_url() {
    let mut state = MediaControlsState::default();
    state.players = vec![
        sample_player("chromium", "Song A", "", 30.0),
        sample_player("spotify", "Song A", "https://example.com/art.jpg", 30.5),
        sample_player("mpv", "Movie B", "", 10.0),
    ];
    let list = state.meaningful_players();
    assert_eq!(list.len(), 2);
    assert_eq!(list[0].id, "spotify");
    assert_eq!(list[1].id, "mpv");
}

#[test]
fn playback_controls_seek_shuffle_loop_and_songrec() {
    let mut state = MediaControlsState::default();
    state.players = vec![sample_player("spotify", "Song A", "art.jpg", 10.0)];

    assert_eq!(
        state.play_pause(),
        Some(MediaControlsAction::PlayPause {
            player_id: "spotify".into()
        })
    );
    assert!(!state.active_player().unwrap().is_playing);

    assert_eq!(
        state.seek_to(999.0),
        Some(MediaControlsAction::SeekTo {
            player_id: "spotify".into(),
            position_secs: 200.0,
        })
    );
    assert_eq!(
        state.toggle_shuffle(),
        Some(MediaControlsAction::SetShuffle {
            player_id: "spotify".into(),
            shuffle: true,
        })
    );
    assert_eq!(
        state.cycle_loop(),
        Some(MediaControlsAction::SetLoopStatus {
            player_id: "spotify".into(),
            loop_status: LoopStatus::Playlist,
        })
    );
    assert_eq!(state.trigger_songrec(), MediaControlsAction::IdentifyTrackSongRec);
    assert_eq!(state.songrec, SongRecState::Listening);
}
