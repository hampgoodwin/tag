use bevy::prelude::*;

fn main() {
    App::new()
        .add_plugins(DefaultPlugins.set(WindowPlugin {
            primary_window: Some(Window {
                title: "Tag".into(),
                resolution: (1000, 720).into(),
                ..default()
            }),
            ..default()
        }))
        .init_state::<AppState>()
        .add_sub_state::<PlayState>()
        .insert_resource(ClearColor(Color::srgb(0.05, 0.07, 0.10)))
        .insert_resource(ArenaBounds {
            half_size: Vec2::new(ARENA_WIDTH * 0.5, ARENA_HEIGHT * 0.5),
        })
        .init_resource::<MatchOutcome>()
        .add_message::<CollisionMessage>()
        // Permanent 2D camera
        .add_systems(Startup, setup_camera)
        // State entry screens & match setup
        .add_systems(OnEnter(AppState::MainMenu), spawn_main_menu)
        .add_systems(
            OnEnter(AppState::Playing),
            (
                reset_match_resources,
                spawn_arena,
                spawn_player,
                spawn_npcs,
                spawn_hud,
            ),
        )
        .add_systems(OnEnter(PlayState::Paused), spawn_pause_menu)
        .add_systems(OnEnter(AppState::GameOver), spawn_game_over_menu)
        // Physics & round rules — ONLY tick when unpaused in Playing!
        .add_systems(
            FixedUpdate,
            (
                tick_tag_cooldowns,
                player_input,
                npc_steering,
                apply_velocity,
                resolve_character_collisions,
                confine_to_arena,
                handle_tag_transfers,
                update_round_phase,
            )
                .chain()
                .run_if(in_state(PlayState::Running)),
        )
        // Visuals, HUD & Esc toggle while in Playing
        .add_systems(
            Update,
            (toggle_pause_on_escape, sync_character_colors, update_hud)
                .run_if(in_state(AppState::Playing)),
        )
        .run();
}

pub const ARENA_WIDTH: f32 = 800.0;
pub const ARENA_HEIGHT: f32 = 560.0;
pub const WALL_THICKNESS: f32 = 16.0;

#[derive(Resource, Clone, Copy, Debug)]
pub struct ArenaBounds {
    pub half_size: Vec2,
}

#[derive(Component)]
pub struct Wall;

fn setup_camera(mut commands: Commands) {
    commands.spawn(Camera2d);
}

fn spawn_arena(mut commands: Commands, arena: Res<ArenaBounds>) {
    let full_size = arena.half_size * 2.0;
    let wall_color = Color::srgb(0.28, 0.34, 0.45);

    // Open Arena Floor (z=0.0)
    commands.spawn((
        DespawnOnExit(AppState::Playing),
        Sprite::from_color(Color::srgb(0.11, 0.14, 0.19), full_size),
        Transform::from_xyz(0.0, 0.0, 0.0),
    ));

    // Arena perimiter walls
    let half_w = arena.half_size.x;
    let half_h = arena.half_size.y;
    let half_t = WALL_THICKNESS * 0.5;

    let walls = [
        (
            0.0,
            half_h + half_t,
            full_size.x + WALL_THICKNESS * 2.0,
            WALL_THICKNESS,
        ), // top
        (
            0.0,
            -(half_h + half_t),
            full_size.x + WALL_THICKNESS * 2.0,
            WALL_THICKNESS,
        ), // bottom
        (-(half_w + half_t), 0.0, WALL_THICKNESS, full_size.y), // left
        (half_w + half_t, 0.0, WALL_THICKNESS, full_size.y),    // right
    ];

    for (x, y, w, h) in walls {
        commands.spawn((
            Wall,
            Sprite::from_color(wall_color, Vec2::new(w, h)),
            Transform::from_xyz(x, y, 1.0),
        ));
    }
}

// Characters

pub const CHARACTER_SIZE: f32 = 28.0;
pub const BASE_SPEED: f32 = 220.0;
pub const PLAYER_SPEED_MULTIPLIER: f32 = 1.2;
pub const PLAYER_ACCEL: f32 = 18.0;

#[derive(Component)]
pub struct Character;

#[derive(Component)]
pub struct Player;

#[derive(Component, Default, Clone, Copy, Debug, Deref, DerefMut)]
pub struct Velocity(pub Vec2);

#[derive(Component, Clone, Copy, Debug)]
pub struct MoveSpeed(pub f32);

#[derive(Component, Clone, Copy, Debug)]
pub struct Collider {
    pub half_size: Vec2,
}

// Spawn players system
fn spawn_player(mut commands: Commands) {
    commands.spawn((
        DespawnOnExit(AppState::Playing),
        Character,
        Player,
        Sprite::from_color(Color::srgb(0.30, 0.67, 0.97), Vec2::splat(CHARACTER_SIZE)),
        Transform::from_xyz(0.0, 0.0, 2.0),
        Velocity::default(),
        MoveSpeed(BASE_SPEED * PLAYER_SPEED_MULTIPLIER),
        Collider {
            half_size: Vec2::splat(CHARACTER_SIZE * 0.5),
        },
    ));
}

fn player_input(
    keyboard: Res<ButtonInput<KeyCode>>,
    time: Res<Time>,
    mut query: Query<(&MoveSpeed, &mut Velocity), With<Player>>,
) {
    let mut dir = Vec2::ZERO;
    if keyboard.pressed(KeyCode::KeyW) || keyboard.pressed(KeyCode::ArrowUp) {
        dir.y += 1.0;
    }
    if keyboard.pressed(KeyCode::KeyS) || keyboard.pressed(KeyCode::ArrowDown) {
        dir.y -= 1.0;
    }
    if keyboard.pressed(KeyCode::KeyD) || keyboard.pressed(KeyCode::ArrowRight) {
        dir.x += 1.0;
    }
    if keyboard.pressed(KeyCode::KeyA) || keyboard.pressed(KeyCode::ArrowLeft) {
        dir.x -= 1.0;
    }

    let unit_dir = dir.normalize_or_zero();
    let blend = (PLAYER_ACCEL * time.delta_secs()).min(1.0);

    for (speed, mut velocity) in &mut query {
        let desired = unit_dir * speed.0;
        velocity.0 = velocity.0.lerp(desired, blend);
    }
}

fn apply_velocity(time: Res<Time>, mut query: Query<(&Velocity, &mut Transform)>) {
    let dt = time.delta_secs();
    for (velocity, mut transform) in &mut query {
        transform.translation += velocity.0.extend(0.0) * dt;
    }
}

fn confine_to_arena(
    arena: Res<ArenaBounds>,
    mut query: Query<(&mut Transform, &mut Velocity, &Collider)>,
) {
    for (mut transform, mut velocity, collider) in &mut query {
        let limit = arena.half_size - collider.half_size;

        if transform.translation.x > limit.x {
            transform.translation.x = limit.x;
            if velocity.0.x > 0.0 {
                velocity.0.x = 0.0;
            }
        } else if transform.translation.x < -limit.x {
            transform.translation.x = -limit.x;
            if velocity.0.x < 0.0 {
                velocity.0.x = 0.0;
            }
        }

        if transform.translation.y > limit.y {
            transform.translation.y = limit.y;
            if velocity.0.y > 0.0 {
                velocity.0.y = 0.0;
            }
        } else if transform.translation.y < -limit.y {
            transform.translation.y = -limit.y;
            if velocity.0.y < 0.0 {
                velocity.0.y = 0.0;
            }
        }
    }
}

// Non-Player Characters
pub const NPC_COUNT: usize = 5;
pub const NPC_STEER_ACCEL: f32 = 6.0;
pub const RESTITUTION: f32 = 0.85;

#[derive(Component)]
struct Npc;

fn spawn_npcs(mut commands: Commands) {
    let npc_color = Color::srgb(0.41, 0.86, 0.49);
    for i in 0..NPC_COUNT {
        let angle = (i as f32 / NPC_COUNT as f32) * std::f32::consts::TAU;
        let pos = Vec2::from_angle(angle) * 180.0;
        let initial_dirs = Vec2::from_angle(angle + 1.2);

        let mut entity_cmds = commands.spawn((
            DespawnOnExit(AppState::Playing),
            Character,
            Npc,
            Sprite::from_color(npc_color, Vec2::splat(CHARACTER_SIZE)),
            Transform::from_xyz(pos.x, pos.y, 2.0),
            Velocity(initial_dirs * BASE_SPEED),
            MoveSpeed(BASE_SPEED),
            Collider {
                half_size: Vec2::splat(CHARACTER_SIZE * 0.5),
            },
        ));

        if i == 0 {
            entity_cmds.insert(IsIt);
        }
    }
}

fn npc_steering(
    time: Res<Time>,
    arena: Res<ArenaBounds>,
    all_characters: Query<(Entity, &Transform, Option<&IsIt>), With<Character>>,
    mut npcs: Query<(Entity, &Transform, &MoveSpeed, &mut Velocity, Option<&IsIt>), With<Npc>>,
) {
    let snapshot: Vec<(Entity, Vec2, bool)> = all_characters
        .iter()
        .map(|(e, tf, is_it)| (e, tf.translation.truncate(), is_it.is_some()))
        .collect();

    let it_pos = snapshot
        .iter()
        .find(|&&(_, _, is_it)| is_it)
        .map(|&(_, pos, _)| pos);

    let dt = time.delta_secs();
    let blend = (NPC_STEER_ACCEL * dt).min(1.0);
    let wall_margin = 85.0;

    for (entity, transform, speed, mut velocity, is_it) in &mut npcs {
        let pos = transform.translation.truncate();
        let mut steer = Vec2::ZERO;

        if is_it.is_some() {
            if let Some(&(_, target_pos, _)) = snapshot
                .iter()
                .filter(|&&(other_e, _, _)| other_e != entity)
                .min_by(|&&(_, pos_a, _), &&(_, pos_b, _)| {
                    pos.distance(pos_a).total_cmp(&pos.distance_squared(pos_b))
                })
            {
                steer = (target_pos - pos).normalize_or_zero();
            }
        } else {
            if let Some(threat_pos) = it_pos {
                let away = pos - threat_pos;
                let dist = away.length().max(1.0);
                let urgency = (280.0 / dist).clamp(0.8, 2.2);
                steer += (away / dist) * urgency;
            } else {
                steer += velocity.0.normalize_or(Vec2::X);
            }

            for &(other_e, other_pos, _) in &snapshot {
                if other_e == entity {
                    continue;
                }

                let away = pos - other_pos;
                let dist = away.length();
                if dist > 0.001 && dist < 85.0 {
                    steer += (away / dist) * ((85.0 - dist) / 85.0) * 1.2;
                }
            }

            let dist_right = arena.half_size.x - pos.x;
            let dist_left = arena.half_size.x + pos.x;
            let dist_top = arena.half_size.y - pos.y;
            let dist_bottom = arena.half_size.y + pos.y;

            if dist_right < wall_margin {
                steer.x -= ((wall_margin - dist_right) / wall_margin) * 2.6;
            }
            if dist_left < wall_margin {
                steer.x += ((wall_margin - dist_left) / wall_margin) * 2.6;
            }
            if dist_top < wall_margin {
                steer.y -= ((wall_margin - dist_top) / wall_margin) * 2.6;
            }
            if dist_bottom < wall_margin {
                steer.y += ((wall_margin - dist_bottom) / wall_margin) * 2.6;
            }
        }

        let desired_vel = steer.normalize_or_zero() * speed.0;
        velocity.0 = velocity.0.lerp(desired_vel, blend);
    }
}

fn resolve_character_collisions(
    mut query: Query<(Entity, &mut Transform, &mut Velocity, &Collider), With<Character>>,
    mut collisions: MessageWriter<CollisionMessage>,
) {
    let mut combinations = query.iter_combinations_mut();

    while let Some(
        [
            (entity_a, mut tf_a, mut vel_a, col_a),
            (entity_b, mut tf_b, mut vel_b, col_b),
        ],
    ) = combinations.fetch_next()
    {
        let pos_a = tf_a.translation.truncate();
        let pos_b = tf_b.translation.truncate();
        let delta = pos_b - pos_a;

        let overlap_x = (col_a.half_size.x + col_b.half_size.x) - delta.x.abs();
        let overlap_y = (col_a.half_size.y + col_b.half_size.y) - delta.y.abs();

        if overlap_x > 0.0 && overlap_y > 0.0 {
            collisions.write(CollisionMessage(entity_a, entity_b));
            let (normal, penetration) = if overlap_x < overlap_y {
                let sign = if delta.x >= 0.0 { 1.0 } else { -1.0 };
                (Vec2::new(sign, 0.0), overlap_x)
            } else {
                let sign = if delta.y >= 0.0 { 1.0 } else { -1.0 };
                (Vec2::new(0.0, sign), overlap_y)
            };

            let correction = normal * (penetration * 0.5);
            tf_a.translation.x -= correction.x;
            tf_a.translation.y -= correction.y;
            tf_b.translation.x += correction.x;
            tf_b.translation.y += correction.y;

            let rel_vel = vel_b.0 - vel_a.0;
            let vel_along_normal = rel_vel.dot(normal);

            if vel_along_normal < 0.0 {
                let impulse = normal * (-(1.0 + RESTITUTION) * vel_along_normal * 0.5);
                vel_a.0 -= impulse;
                vel_b.0 += impulse;
            }
        }
    }
}

// Tag

pub const TAG_COOLDOWN_SECS: f32 = 0.45;

#[derive(Component)]
pub struct IsIt;

#[derive(Component)]
pub struct TagCooldown(pub Timer);

#[derive(Message, Clone, Copy, Debug)]
pub struct CollisionMessage(pub Entity, pub Entity);

fn tick_tag_cooldowns(
    mut commands: Commands,
    time: Res<Time>,
    mut query: Query<(Entity, &mut TagCooldown)>,
) {
    let dt = time.delta();
    for (entity, mut cooldown) in &mut query {
        if cooldown.0.tick(dt).is_finished() {
            commands.entity(entity).remove::<TagCooldown>();
        }
    }
}

fn handle_tag_transfers(
    mut commands: Commands,
    mut collisions: MessageReader<CollisionMessage>,
    mut phase: ResMut<RoundPhase>,
    it_query: Query<Entity, With<IsIt>>,
    cooldowns: Query<&TagCooldown>,
) {
    let Some(it_entity) = it_query.iter().next() else {
        return;
    };

    for &CollisionMessage(a, b) in collisions.read() {
        let (old_it, new_it) = if a == it_entity {
            (a, b)
        } else if b == it_entity {
            (b, a)
        } else {
            continue;
        };

        if cooldowns.contains(old_it) || cooldowns.contains(new_it) {
            continue;
        }

        commands
            .entity(old_it)
            .remove::<IsIt>()
            .insert(TagCooldown(Timer::from_seconds(
                TAG_COOLDOWN_SECS,
                TimerMode::Once,
            )));
        commands.entity(new_it).insert(IsIt);

        if let RoundPhase::ActiveTag { timer } = &mut *phase {
            timer.reset();
        }

        break;
    }
}

fn sync_character_colors(
    phase: Res<RoundPhase>,
    mut query: Query<(Entity, &mut Sprite, Option<&Player>, Option<&IsIt>), With<Character>>,
) {
    let flashing_target = match &*phase {
        RoundPhase::FlashingNext {
            target,
            flash_on: true,
            ..
        } => Some(*target),
        _ => None,
    };

    for (entity, mut sprite, player, is_it) in &mut query {
        if Some(entity) == flashing_target {
            sprite.color = Color::srgb(1.0, 0.88, 0.32);
            continue;
        }
        sprite.color = match (is_it.is_some(), player.is_some()) {
            (true, true) => Color::srgb(1.0, 0.45, 0.20),
            (true, false) => Color::srgb(0.95, 0.26, 0.26),
            (false, true) => Color::srgb(0.35, 0.67, 0.97),
            (false, false) => Color::srgb(0.41, 0.86, 0.49),
        }
    }
}

// Elimination

#[derive(Resource)]
pub enum RoundPhase {
    ActiveTag {
        timer: Timer, // 10.0s Once
    },
    FlashingNext {
        target: Entity,
        timer: Timer,
        flash_tick: Timer,
        flash_on: bool,
    },
}

impl RoundPhase {
    pub fn new_active() -> Self {
        Self::ActiveTag {
            timer: Timer::from_seconds(ELIMINATION_SECS, TimerMode::Once),
        }
    }
}

pub const ELIMINATION_SECS: f32 = 10.0;
pub const FLASH_SECS: f32 = 5.0;

#[derive(Resource, Default, Clone, Copy, PartialEq, Eq, Debug)]
pub enum MatchOutcome {
    #[default]
    Ongoing,
    PlayerEliminated,
    PlayerWon,
}

fn update_round_phase(
    mut commands: Commands,
    time: Res<Time>,
    mut phase: ResMut<RoundPhase>,
    mut outcome: ResMut<MatchOutcome>,
    mut next_app_state: ResMut<NextState<AppState>>,
    characters: Query<(Entity, Option<&Player>, Option<&IsIt>), With<Character>>,
) {
    if *outcome != MatchOutcome::Ongoing {
        return;
    }

    let dt = time.delta();

    match &mut *phase {
        RoundPhase::ActiveTag { timer } => {
            if timer.tick(dt).just_finished() {
                let Some((eliminated, was_player, _)) =
                    characters.iter().find(|&(_, _, is_it)| is_it.is_some())
                else {
                    return;
                };

                commands.entity(eliminated).despawn();

                if was_player.is_some() {
                    *outcome = MatchOutcome::PlayerEliminated;
                    next_app_state.set(AppState::GameOver);
                    return;
                }

                let survivors: Vec<Entity> = characters
                    .iter()
                    .filter(|&(e, _, _)| e != eliminated)
                    .map(|(e, _, _)| e)
                    .collect();

                if survivors.len() <= 1 {
                    *outcome = MatchOutcome::PlayerWon;
                    next_app_state.set(AppState::GameOver);
                    return;
                }

                let next_idx = rand::random_range(0..survivors.len());
                let chosen = survivors[next_idx];

                *phase = RoundPhase::FlashingNext {
                    target: chosen,
                    timer: Timer::from_seconds(5.0, TimerMode::Once),
                    flash_tick: Timer::from_seconds(0.14, TimerMode::Repeating),
                    flash_on: true,
                }
            }
        }
        RoundPhase::FlashingNext {
            target,
            timer,
            flash_tick,
            flash_on,
        } => {
            if flash_tick.tick(dt).just_finished() {
                *flash_on = !*flash_on;
            }
            if timer.tick(dt).just_finished() {
                let next_it = *target;
                commands.entity(next_it).insert(IsIt);
                *phase = RoundPhase::new_active();
            }
        }
    }
}

// HUD

#[derive(Component)]
pub struct HudTimerText;

#[derive(Component)]
pub struct HudSurvivorsText;

fn spawn_hud(mut commands: Commands) {
    commands.spawn((
        DespawnOnExit(AppState::Playing),
        Node {
            position_type: PositionType::Absolute,
            top: Val::Px(10.0),
            left: Val::Px(0.0),
            width: Val::Percent(100.0),
            justify_content: JustifyContent::Center,
            ..default()
        },
        Pickable::IGNORE,
        children![(
            Node {
                padding: UiRect::axes(Val::Px(18.0), Val::Px(8.0)),
                column_gap: Val::Px(22.0),
                align_items: AlignItems::Center,
                border: UiRect::all(Val::Px(1.0)),
                border_radius: BorderRadius::all(Val::Px(8.0)),
                ..default()
            },
            BackgroundColor(Color::srgba(0.08, 0.10, 0.14, 0.92)),
            BorderColor::all(Color::srgb(0.22, 0.28, 0.38)),
            children![
                (
                    HudTimerText,
                    Text::new("IT ELIMINATED IN: 10.0s"),
                    TextFont::from_font_size(18.0),
                    TextColor(Color::srgb(0.92, 0.95, 0.98)),
                ),
                (
                    HudTimerText,
                    Text::new("SURVIVORS: 10.0s"),
                    TextFont::from_font_size(14.0),
                    TextColor(Color::srgb(0.55, 0.62, 0.70)),
                ),
            ]
        )],
    ));
}

fn update_hud(
    phase: Res<RoundPhase>,
    outcome: Res<MatchOutcome>,
    characters: Query<(), With<Character>>,
    mut timer_q: Query<
        (&mut Text, &mut TextColor),
        (With<HudTimerText>, Without<HudSurvivorsText>),
    >,
    mut surv_q: Query<&mut Text, (With<HudSurvivorsText>, Without<HudTimerText>)>,
) {
    let survivor_count = characters.iter().count();
    for mut text in &mut surv_q {
        text.0 = format!("SURVIVORS: {survivor_count}");
    }

    for (mut text, mut color) in &mut timer_q {
        match *outcome {
            MatchOutcome::PlayerEliminated => {
                text.0 = "GAME OVER - ELIMINATED!".to_string();
                color.0 = Color::srgb(0.97, 0.32, 0.29);
                return;
            }
            MatchOutcome::PlayerWon => {
                text.0 = "VICTORY - YOU SURIVED!".to_string();
                color.0 = Color::srgb(0.25, 0.85, 0.45);
                return;
            }
            MatchOutcome::Ongoing => {}
        }

        match &*phase {
            RoundPhase::ActiveTag { timer } => {
                let rem = timer.remaining_secs();
                text.0 = format!("IT ELIMINATED IN: {rem:.1}s");
                color.0 = if rem <= 3.0 {
                    Color::srgb(0.98, 0.35, 0.30)
                } else {
                    Color::srgb(0.92, 0.95, 0.98)
                }
            }
            RoundPhase::FlashingNext { timer, .. } => {
                let rem = timer.remaining_secs();
                text.0 = format!("NEXT IT FLASHING: {rem:.1}s");
                color.0 = Color::srgb(1.0, 0.85, 0.32);
            }
        }
    }
}

// States

#[derive(States, Default, Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum AppState {
    #[default]
    MainMenu,
    Playing,
    GameOver,
}

#[derive(SubStates, Default, Clone, Copy, PartialEq, Eq, Hash, Debug)]
#[source(AppState = AppState::Playing)]
pub enum PlayState {
    #[default]
    Running,
    Paused,
}

fn reset_match_resources(mut commands: Commands) {
    commands.insert_resource(RoundPhase::new_active());
    commands.insert_resource(MatchOutcome::Ongoing);
}

const BTN_BG: Color = Color::srgb(0.14, 0.18, 0.25);
const BTN_HOVER_BG: Color = Color::srgb(0.24, 0.30, 0.42);
const BTN_BORDER: Color = Color::srgb(0.35, 0.43, 0.56);

fn style_button_hover(entity_cmds: &mut EntityCommands) {
    entity_cmds
        .observe(
            |enter: On<PointerEnter>, mut bgs: Query<&mut BackgroundColor>| {
                if let Ok(mut bg) = bgs.get_mut(enter.entity) {
                    bg.0 = BTN_HOVER_BG;
                }
            },
        )
        .observe(
            |leave: On<PointerLeave>, mut bgs: Query<&mut BackgroundColor>| {
                if let Ok(mut bg) = bgs.get_mut(leave.entity) {
                    bg.0 = BTN_BG;
                }
            },
        );
}

fn button_bundle(label: impl Into<String>) -> impl Bundle {
    (
        Node {
            width: Val::Px(220.0),
            height: Val::Px(48.0),
            justify_content: JustifyContent::Center,
            align_items: AlignItems::Center,
            border: UiRect::all(Val::Px(1.5)),
            border_radius: BorderRadius::all(Val::Px(8.0)),
            ..default()
        },
        BackgroundColor(BTN_BG),
        BorderColor::all(BTN_BORDER),
        children![(
            Text::new(label),
            TextFont::from_font_size(18.0),
            TextColor(Color::srgb(0.95, 0.97, 1.0)),
            Pickable::IGNORE,
        )],
    )
}

fn spawn_main_menu(mut commands: Commands) {
    let root = commands
        .spawn((
            DespawnOnExit(AppState::Playing),
            Node { ..default() },
            BackgroundColor(Color::srgb(0.05, 0.07, 0.10)),
            children![
                (
                    Text::new("TAG"),
                    TextFont::from_font_size(52.0),
                    TextColor(Color::srgb(0.97, 0.51, 0.40))
                ),
                (
                    Text::new("WASD / Arrows to move (1.2x speed) * Avoid holding IT > 10s"),
                    TextFont::from_font_size(15.0),
                    TextColor(Color::srgb(0.55, 0.60, 0.68))
                )
            ],
        ))
        .id();

    let mut start_btn = commands.spawn((ChildOf(root), button_bundle("Start")));
    style_button_hover(&mut start_btn);
    start_btn.observe(
        |click: On<PointerClick>, mut next_state: ResMut<NextState<AppState>>| {
            if click.button == PointerButton::Primary {
                next_state.set(AppState::Playing);
            }
        },
    );
}

fn toggle_pause_on_escape(
    keyboard: Res<ButtonInput<KeyCode>>,
    play_state: Res<State<PlayState>>,
    mut next_play_state: ResMut<NextState<PlayState>>,
) {
    if keyboard.just_pressed(KeyCode::Escape) {
        match play_state.get() {
            PlayState::Running => next_play_state.set(PlayState::Paused),
            PlayState::Paused => next_play_state.set(PlayState::Running),
        }
    };
}

fn spawn_pause_menu(mut commands: Commands) {
    let root = commands
        .spawn((
            DespawnOnExit(PlayState::Paused),
            GlobalZIndex(10), // Guarantees the pause backdrop renders above the HUD
            Node {
                position_type: PositionType::Absolute,
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                flex_direction: FlexDirection::Column,
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                row_gap: Val::Px(14.0),
                ..default()
            },
            BackgroundColor(Color::srgba(0.03, 0.04, 0.07, 0.78)),
            children![
                (
                    Text::new("PAUSED"),
                    TextFont::from_font_size(38.0),
                    TextColor(Color::srgb(0.95, 0.97, 1.0)),
                ),
                (
                    Text::new("Press Esc to resume"),
                    TextFont::from_font_size(14.0),
                    TextColor(Color::srgb(0.55, 0.62, 0.70)),
                ),
            ],
        ))
        .id();

    let mut restart_btn = commands.spawn((ChildOf(root), button_bundle("Restart")));
    style_button_hover(&mut restart_btn);
    restart_btn.observe(
        |click: On<PointerClick>,
         mut next_play: ResMut<NextState<PlayState>>,
         mut next_app: ResMut<NextState<AppState>>| {
            if click.button == PointerButton::Primary {
                next_play.set(PlayState::Running);
                next_app.set(AppState::Playing);
            }
        },
    );

    let mut quit_btn = commands.spawn((ChildOf(root), button_bundle("Quit")));
    style_button_hover(&mut quit_btn);
    quit_btn.observe(
        |click: On<PointerClick>, mut exit: MessageWriter<AppExit>| {
            if click.button == PointerButton::Primary {
                exit.write(AppExit::Success);
            }
        },
    );
}

fn spawn_game_over_menu(mut commands: Commands, outcome: Res<MatchOutcome>) {
    let (headline, headline_color) = match *outcome {
        MatchOutcome::PlayerWon => ("VICTORY!", Color::srgb(0.25, 0.86, 0.48)),
        _ => ("GAME OVER — ELIMINATED", Color::srgb(0.97, 0.34, 0.30)),
    };

    let root = commands
        .spawn((
            DespawnOnExit(AppState::GameOver),
            Node {
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                flex_direction: FlexDirection::Column,
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                row_gap: Val::Px(16.0),
                ..default()
            },
            BackgroundColor(Color::srgb(0.05, 0.07, 0.10)),
            children![(
                Text::new(headline),
                TextFont::from_font_size(38.0),
                TextColor(headline_color),
            )],
        ))
        .id();

    let mut restart_btn = commands.spawn((ChildOf(root), button_bundle("Restart")));
    style_button_hover(&mut restart_btn);
    restart_btn.observe(
        |click: On<PointerClick>, mut next_app: ResMut<NextState<AppState>>| {
            if click.button == PointerButton::Primary {
                next_app.set(AppState::Playing);
            }
        },
    );

    let mut quit_btn = commands.spawn((ChildOf(root), button_bundle("Quit")));
    style_button_hover(&mut quit_btn);
    quit_btn.observe(
        |click: On<PointerClick>, mut exit: MessageWriter<AppExit>| {
            if click.button == PointerButton::Primary {
                exit.write(AppExit::Success);
            }
        },
    );
}
