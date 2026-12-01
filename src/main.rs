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
        .insert_resource(ClearColor(Color::srgb(0.05, 0.07, 0.10)))
        .insert_resource(ArenaBounds {
            half_size: Vec2::new(ARENA_WIDTH * 0.5, ARENA_HEIGHT * 0.5),
        })
        .add_systems(
            Startup,
            (setup_camera, spawn_arena, spawn_player, spawn_npcs),
        )
        .add_message::<CollisionMessage>()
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
            )
                .chain(),
        )
        .add_systems(Update, sync_character_colors)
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

        break;
    }
}

fn sync_character_colors(
    mut query: Query<(&mut Sprite, Option<&Player>, Option<&IsIt>), With<Character>>,
) {
    for (mut sprite, player, is_it) in &mut query {
        sprite.color = match (is_it.is_some(), player.is_some()) {
            (true, true) => Color::srgb(1.0, 0.45, 0.20),
            (true, false) => Color::srgb(0.95, 0.26, 0.26),
            (false, true) => Color::srgb(0.35, 0.67, 0.97),
            (false, false) => Color::srgb(0.41, 0.86, 0.49),
        }
    }
}
