use super::*;

#[test]
fn early_roster_audit_parity_brommando_broracus_macbrover_dredd_indiana_ash_bronan() {
    // 1) Brommando (id=1): slow 0.85s RPG that launches at 150 px/s, accelerates,
    //    and special launches staggered 4-rocket DrunkRocket barrage.
    let mut app = flat_test_app();
    app.insert_resource(ActiveBroDef(bro_defs::BROS[1]));
    app.insert_resource(ActiveSpecialBuffs::default());
    app.add_message::<Explosion>();
    app.add_message::<VfxEvent>();
    app.add_message::<Sfx>();
    app.add_systems(
        Update,
        (
            update_special_buffs.after(update_player),
            update_bullets.after(update_special_buffs),
        ),
    );
    for i in 0..10 {
        step_app(
            &mut app,
            PlayerInput {
                fire_held: true,
                fire_just_pressed: i == 0,
                ..Default::default()
            },
        );
    }
    assert_eq!(
        app.world_mut().query::<&Bullet>().iter(app.world()).count(),
        1,
        "Brommando RPG fires once in 0.16s (weighty 0.85s cadence, not machine gun)"
    );
    // Special launches 1 rocket immediately + 3 staggered rockets over 0.45s.
    step_app(
        &mut app,
        PlayerInput {
            special_just_pressed: true,
            ..Default::default()
        },
    );
    for _ in 0..40 {
        step_app(&mut app, PlayerInput::default());
    }
    let drunks = app
        .world_mut()
        .query::<&Bullet>()
        .iter(app.world())
        .filter(|b| b.def.class == "DrunkRocket")
        .count();
    assert!(
        drunks >= 3,
        "Brommando staggered DrunkRocket barrage fires follow-up rockets ({drunks})"
    );

    // 2) Broracus (id=2): billowing 2-stream short-range flamethrower (120..150 px/s).
    let mut app2 = flat_test_app();
    app2.insert_resource(ActiveBroDef(bro_defs::BROS[2]));
    app2.insert_resource(ActiveSpecialBuffs::default());
    for i in 0..4 {
        step_app(
            &mut app2,
            PlayerInput {
                fire_held: true,
                fire_just_pressed: i == 0,
                ..Default::default()
            },
        );
    }
    let flames: Vec<f32> = app2
        .world_mut()
        .query::<&Bullet>()
        .iter(app2.world())
        .map(|b| b.vel.x)
        .collect();
    assert!(
        flames.len() >= 2 && flames.iter().all(|&vx| vx > 100.0 && vx < 200.0),
        "Broracus fires dual short-range flame streams ({flames:?})"
    );

    // 3) MacBrover (id=5): arcing sticky dynamite (`vy > 80`, `vx ~ 100`).
    let mut app5 = flat_test_app();
    app5.insert_resource(ActiveBroDef(bro_defs::BROS[5]));
    app5.insert_resource(ActiveSpecialBuffs::default());
    for i in 0..4 {
        step_app(
            &mut app5,
            PlayerInput {
                fire_held: true,
                fire_just_pressed: i == 0,
                ..Default::default()
            },
        );
    }
    let dyn_vel = app5
        .world_mut()
        .query::<&Bullet>()
        .iter(app5.world())
        .next()
        .expect("dynamite thrown")
        .vel;
    assert!(
        dyn_vel.x > 80.0 && dyn_vel.x < 140.0 && dyn_vel.y > 80.0,
        "MacBrover arcs dynamite instead of shooting flat 400 px/s ({dyn_vel:?})"
    );

    // 4) BroDredd (id=7): steerable RemoteRocket turns upward when holding Up!
    let mut app7 = flat_test_app();
    app7.insert_resource(ActiveBroDef(bro_defs::BROS[7]));
    app7.insert_resource(ActiveSpecialBuffs::default());
    app7.add_message::<Explosion>();
    app7.add_systems(
        Update,
        (
            update_special_retriggers.before(update_player),
            update_special_buffs.after(update_player),
        ),
    );
    step_app(
        &mut app7,
        PlayerInput {
            special_just_pressed: true,
            ..Default::default()
        },
    );
    for _ in 0..16 {
        step_app(
            &mut app7,
            PlayerInput {
                move_y: 1.0,
                ..Default::default()
            },
        );
    }
    let rvel = app7
        .world_mut()
        .query::<&Bullet>()
        .iter(app7.world())
        .find(|b| b.def.class == "RemoteRocket")
        .expect("RemoteRocket active")
        .vel;
    assert!(
        rvel.y > 80.0,
        "holding Up steers BroDredd's RemoteRocket upward ({rvel:?})"
    );

    // 5) Indiana Brones (id=12): Primary = Whip (Sfx::Whip + FlashStun),
    //    Special = 800 px/s Magnum (Sfx::Magnum + recoil!).
    let mut app12 = flat_test_app();
    app12.insert_resource(ActiveBroDef(bro_defs::BROS[12]));
    app12.insert_resource(ActiveSpecialBuffs::default());
    app12.add_message::<FlashStun>();
    app12.add_message::<Sfx>();
    let pe12 = app12
        .world_mut()
        .query_filtered::<Entity, With<Player>>()
        .single(app12.world())
        .unwrap();
    let mut sfx12 = Vec::new();
    for i in 0..4 {
        step_app(
            &mut app12,
            PlayerInput {
                fire_held: true,
                fire_just_pressed: i == 0,
                ..Default::default()
            },
        );
        sfx12.extend(app12.world_mut().resource_mut::<Messages<Sfx>>().drain());
    }
    assert!(
        sfx12.contains(&Sfx::Whip),
        "Indiana Brones primary cracks his whip"
    );
    step_app(
        &mut app12,
        PlayerInput {
            special_just_pressed: true,
            ..Default::default()
        },
    );
    sfx12.extend(app12.world_mut().resource_mut::<Messages<Sfx>>().drain());
    assert!(
        app12.world().get::<Player>(pe12).unwrap().vel.x < -20.0,
        "Magnum kicks Indiana backward immediately on PressSpecial"
    );
    for _ in 0..4 {
        step_app(&mut app12, PlayerInput::default());
        sfx12.extend(app12.world_mut().resource_mut::<Messages<Sfx>>().drain());
    }
    assert!(
        sfx12.contains(&Sfx::Magnum),
        "Indiana Brones special fires his .44 Magnum"
    );
    assert!(
        app12
            .world_mut()
            .query::<&Bullet>()
            .iter(app12.world())
            .any(|b| b.vel.x >= 750.0 && b.def.damage == 15 && b.def.explode_range == 0.0),
        "Magnum slug flies at 800 px/s with exact BulletSnakeBroskin damage=15 and no explosion"
    );

    // 6) Ash Brolliams (id=13): double-barrel Boomstick fires 2 shots then reloads
    //    (ejecting 2 shells + playing Sfx::Reload at 0.15 s remaining)!
    let mut app13 = flat_test_app();
    app13.insert_resource(ActiveBroDef(bro_defs::BROS[13]));
    app13.insert_resource(ActiveSpecialBuffs::default());
    app13.add_message::<Sfx>();
    let mut sfx13 = Vec::new();
    for i in 0..42 {
        step_app(
            &mut app13,
            PlayerInput {
                fire_held: true,
                fire_just_pressed: i == 0,
                ..Default::default()
            },
        );
        sfx13.extend(app13.world_mut().resource_mut::<Messages<Sfx>>().drain());
    }
    assert!(sfx13.contains(&Sfx::Shotgun));
    assert!(
        sfx13.contains(&Sfx::Reload),
        "Ash reloads after emptying both shotgun barrels"
    );

    // 7) Bronan (id=17): holding Fire charges `BronanTheBrobarian.RunGun` /
    //    `FireWeapon` (`BronanTheBrobarian.cs:365-378, 424-433`), releasing a
    //    faster, higher-damage `BulletShockWave` (base dmg 3 + clamp(mash^2*3, 0, 30)).
    let mut app17 = flat_test_app();
    app17.insert_resource(ActiveBroDef(bro_defs::BROS[17]));
    app17.insert_resource(ActiveSpecialBuffs::default());
    app17.add_message::<Explosion>();
    for i in 0..60 {
        step_app(
            &mut app17,
            PlayerInput {
                fire_held: true,
                fire_just_pressed: i == 0,
                ..Default::default()
            },
        );
    }
    for _ in 0..4 {
        step_app(&mut app17, PlayerInput::default());
    }
    assert!(
        app17
            .world_mut()
            .query::<&Bullet>()
            .iter(app17.world())
            .any(|b| b.def.class == "BulletShockWave"
                && b.def.damage > 3
                && (b.vel.x.abs() - 166.7).abs() < 2.0),
        "releasing charged Bronan Great-Sword unleashes a faster, boosted BulletShockWave (BronanTheBrobarian.cs:424-433)"
    );
}

#[test]
fn brominator_minigun_spins_up_ejects_shells_and_pushes_backward() {
    let mut app = flat_test_app();
    app.insert_resource(ActiveBroDef(bro_defs::BROS[10]));
    app.insert_resource(ActiveSpecialBuffs::default());
    app.add_message::<VfxEvent>();
    app.add_message::<Sfx>();
    let pe = app
        .world_mut()
        .query_filtered::<Entity, With<Player>>()
        .single(app.world())
        .unwrap();

    let mut all_sfx = Vec::new();
    let mut all_vfx = Vec::new();
    // First 12 frames (~0.20s < 0.35s wind-up): plays windup SFX, NO bullets yet!
    for i in 0..12 {
        step_app(
            &mut app,
            PlayerInput {
                fire_held: true,
                fire_just_pressed: i == 0,
                ..Default::default()
            },
        );
        all_sfx.extend(app.world_mut().resource_mut::<Messages<Sfx>>().drain());
        all_vfx.extend(app.world_mut().resource_mut::<Messages<VfxEvent>>().drain());
    }
    assert!(all_sfx.contains(&Sfx::MinigunWindup));
    assert_eq!(
        app.world_mut().query::<&Bullet>().iter(app.world()).count(),
        0,
        "minigun must spin up for 0.35s before firing bullets"
    );

    // Hold for another 25 frames (~0.42s): bullets pour out, brass shells eject,
    // and ramping recoil pushes Brominator backward (`vel.x < -30`)!
    for _ in 0..25 {
        step_app(
            &mut app,
            PlayerInput {
                fire_held: true,
                ..Default::default()
            },
        );
        all_sfx.extend(app.world_mut().resource_mut::<Messages<Sfx>>().drain());
        all_vfx.extend(app.world_mut().resource_mut::<Messages<VfxEvent>>().drain());
    }
    let bullets = app.world_mut().query::<&Bullet>().iter(app.world()).count();
    assert!(
        bullets >= 6,
        "spun-up minigun fires rapid stream ({bullets})"
    );
    assert!(
        app.world().get::<Player>(pe).unwrap().vel.x < -30.0,
        "minigun recoil pushes Brominator backward (vel.x={})",
        app.world().get::<Player>(pe).unwrap().vel.x
    );
    assert!(
        all_vfx
            .iter()
            .any(|e| matches!(e, VfxEvent::ShellCasing { .. })),
        "minigun ejects brass shell casings"
    );

    // Release fire: plays MinigunWinddown SFX.
    step_app(&mut app, PlayerInput::default());
    all_sfx.extend(app.world_mut().resource_mut::<Messages<Sfx>>().drain());
    assert!(all_sfx.contains(&Sfx::MinigunWinddown));
}

#[test]
fn brobocop_charge_burst_and_targeting_lock_on_volley() {
    let mut app = flat_test_app();
    app.insert_resource(ActiveBroDef(bro_defs::BROS[11]));
    app.insert_resource(ActiveSpecialBuffs::default());
    app.add_message::<Explosion>();
    app.add_message::<VfxEvent>();
    app.add_message::<Sfx>();
    app.add_systems(
        Update,
        (
            update_special_retriggers.before(update_player),
            update_brobocop_targeting.after(update_player),
        ),
    );
    let pe = app
        .world_mut()
        .query_filtered::<Entity, With<Player>>()
        .single(app.world())
        .unwrap();
    let ppos = app
        .world()
        .get::<Transform>(pe)
        .unwrap()
        .translation
        .truncate();

    // 1) Primary Auto-9 charge-up: hold fire for ~0.6s, release -> fires multi-round burst!
    let mut all_sfx = Vec::new();
    for i in 0..36 {
        step_app(
            &mut app,
            PlayerInput {
                fire_held: true,
                fire_just_pressed: i == 0,
                ..Default::default()
            },
        );
        all_sfx.extend(app.world_mut().resource_mut::<Messages<Sfx>>().drain());
    }
    assert!(all_sfx.contains(&Sfx::BrobocopCharge));
    assert_eq!(
        app.world_mut().query::<&Bullet>().iter(app.world()).count(),
        0,
        "charging Auto-9 holds shots until release"
    );
    for _ in 0..22 {
        step_app(&mut app, PlayerInput::default());
    }
    let burst_bullets = app.world_mut().query::<&Bullet>().iter(app.world()).count();
    assert!(
        burst_bullets >= 6,
        "releasing charged Auto-9 fires rapid multi-round burst ({burst_bullets})"
    );
    // Clear primary bullets before testing special.
    let old: Vec<Entity> = app
        .world_mut()
        .query_filtered::<Entity, With<Bullet>>()
        .iter(app.world())
        .collect();
    for e in old {
        app.world_mut().entity_mut(e).despawn();
    }

    // 2) Special: spawn a Mook ahead, activate RobrocopTargetingSystem, sweep & lock, then fire!
    let dummy_gun = app.world_mut().spawn_empty().id();
    let mook_e = app
        .world_mut()
        .spawn((
            crate::doodads::Mook {
                vel: Vec2::ZERO,
                facing: -1.0,
                grounded: true,
                frame: 0,
                frame_counter: 0.0,
                gun_frame: 0,
                fire_timer: 1.0,
                fire_anim: 0.0,
                alive: true,
                home_x: ppos.x + 80.0,
                patrol_dir: -1.0,
                gun: dummy_gun,
                stun: 0.0,
            },
            Transform::from_xyz(ppos.x + 70.0, ppos.y, 0.0),
        ))
        .id();

    step_app(
        &mut app,
        PlayerInput {
            special_just_pressed: true,
            ..Default::default()
        },
    );
    // Let special animation reach frame 4 and sweep crosshair over the Mook.
    for _ in 0..45 {
        step_app(&mut app, PlayerInput::default());
        all_sfx.extend(app.world_mut().resource_mut::<Messages<Sfx>>().drain());
    }
    let locked_count = app
        .world_mut()
        .query::<&BrobocopTargeting>()
        .iter(app.world())
        .next()
        .map(|t| t.locked.len())
        .unwrap_or(0);
    assert!(
        locked_count >= 1 && all_sfx.contains(&Sfx::TargetLock),
        "sweeping green crosshair locks onto Mook with TargetLock SFX (locked={locked_count})"
    );
    assert!(
        app.world_mut()
            .query::<&BrobocopTargetVisual>()
            .iter(app.world())
            .count()
            >= 5,
        "scan lines, crosshair box, label, and lock bracket spawned"
    );

    // 2nd Special press triggers FireSpecial immediately without spending extra ammo!
    let ammo_before = app.world().get::<Player>(pe).unwrap().special_ammo;
    step_app(
        &mut app,
        PlayerInput {
            special_just_pressed: true,
            ..Default::default()
        },
    );
    for _ in 0..8 {
        step_app(&mut app, PlayerInput::default());
    }
    assert_eq!(
        app.world().get::<Player>(pe).unwrap().special_ammo,
        ammo_before,
        "2nd Special press fires locked volley without spending extra ammo"
    );
    assert!(
        app.world_mut().query::<&Bullet>().iter(app.world()).count() >= 1,
        "Brobocop fires lock-on Auto-9 round straight at locked Mook"
    );
    let _ = mook_e;
}

#[test]
fn noisy_cricket_fires_invisible_700px_beam_with_heavy_recoil_and_blue_blast() {
    let mut app = flat_test_app();
    app.insert_resource(ActiveBroDef(bro_defs::BROS[8]));
    app.add_message::<Explosion>();
    app.add_message::<NoisyExplosion>();
    app.add_message::<VfxEvent>();
    app.add_message::<Sfx>();
    app.add_systems(Update, update_bullets.after(update_player));
    let pe = app
        .world_mut()
        .query_filtered::<Entity, With<Player>>()
        .single(app.world())
        .unwrap();

    let mut all_vfx = Vec::new();
    let mut all_sfx = Vec::new();
    let mut all_noisy = Vec::new();
    for i in 0..18 {
        step_app(
            &mut app,
            PlayerInput {
                fire_held: i < 3,
                fire_just_pressed: i == 0,
                ..Default::default()
            },
        );
        if i == 2 {
            // Verify recoil kick and invisible 700 px/s carrier right after firing!
            let p = app.world().get::<Player>(pe).unwrap();
            assert!(
                p.vel.x < -120.0 && p.vel.y > 80.0 && !p.grounded,
                "Noisy Cricket blasts Bro in Black backward and upward (vel={:?})",
                p.vel
            );
            let mut bq = app.world_mut().query::<(&Bullet, &Sprite)>();
            let (b, sp) = bq.iter(app.world()).next().expect("NoisyCricket spawned");
            assert_eq!(b.def.class, "NoisyCricket");
            assert!(
                (b.vel.x - 700.0).abs() < 1.0,
                "exact 700 px/s speed ({})",
                b.vel.x
            );
            assert_eq!(
                sp.color,
                Color::NONE,
                "MeshRenderer disabled: no rocket sprite drawn"
            );
        }
        all_vfx.extend(app.world_mut().resource_mut::<Messages<VfxEvent>>().drain());
        all_sfx.extend(app.world_mut().resource_mut::<Messages<Sfx>>().drain());
        all_noisy.extend(
            app.world_mut()
                .resource_mut::<Messages<NoisyExplosion>>()
                .drain(),
        );
    }
    assert!(all_sfx.contains(&Sfx::NoisyCricket));
    assert!(
        all_vfx
            .iter()
            .any(|e| matches!(e, VfxEvent::NoisyMuzzleKick { .. })),
        "muzzle kick VFX emitted"
    );
    let beam_segs = all_vfx
        .iter()
        .filter(|e| matches!(e, VfxEvent::NoisyBeamSegment { .. }))
        .count();
    assert!(
        beam_segs >= 5,
        "continuous 16px sine-wave beam segments along flight ({beam_segs})"
    );
    assert!(
        !all_noisy.is_empty(),
        "NoisyCricket detonates into a blue plasma NoisyExplosion"
    );
}

#[test]
fn chasm_fall_kills_hero_and_special_blocks_fire() {
    let mut app = flat_test_app();
    let pe = app
        .world_mut()
        .query_filtered::<Entity, With<Player>>()
        .single(app.world())
        .unwrap();
    app.world_mut().entity_mut(pe).insert(PlayerLife::default());
    // Start special throw while also holding fire: primary gun must not fire.
    step_app(
        &mut app,
        PlayerInput {
            special_just_pressed: true,
            fire_held: true,
            fire_just_pressed: true,
            ..Default::default()
        },
    );
    assert_eq!(
        app.world_mut().query::<&Bullet>().iter(app.world()).count(),
        0
    );
    // BroInBlack (`Brononymous`, id=8): primary is Noisy Cricket (explosive + recoil!),
    // and special is Neuralyzer (wide stun + white flash!).
    app.world_mut()
        .entity_mut(pe)
        .get_mut::<Player>()
        .unwrap()
        .using_special = false;
    app.insert_resource(ActiveBroDef(bro_defs::BROS[8]));
    app.insert_resource(crate::flow::ScreenFlash::default());
    app.add_message::<FlashStun>();
    for i in 0..3 {
        step_app(
            &mut app,
            PlayerInput {
                fire_held: true,
                fire_just_pressed: i == 0,
                ..Default::default()
            },
        );
    }
    assert!(
        app.world().get::<Player>(pe).unwrap().vel.x < -50.0,
        "Noisy Cricket primary kicks BroInBlack backward"
    );
    assert!(
        app.world_mut()
            .query::<&Bullet>()
            .iter(app.world())
            .any(|b| b.def.class == "NoisyCricket" && b.def.explode_range >= 25.0),
        "Noisy Cricket spawns an explosive primary shot"
    );
    step_app(
        &mut app,
        PlayerInput {
            special_just_pressed: true,
            ..Default::default()
        },
    );
    assert!(app.world().get::<Player>(pe).unwrap().using_special);
    let mut neural_stuns = Vec::new();
    for _ in 0..16 {
        step_app(&mut app, PlayerInput::default());
        neural_stuns.extend(
            app.world_mut()
                .resource_mut::<Messages<FlashStun>>()
                .drain(),
        );
    }
    assert!(
        app.world().resource::<crate::flow::ScreenFlash>().timer > 0.0,
        "Neuralyzer triggers bright screen flash"
    );
    assert_eq!(neural_stuns.len(), 1, "Neuralyzer emits a stun pulse");
    assert!(neural_stuns[0].radius >= 120.0);
    // Falling into a bottomless chasm kills the hero via PlayerLife.
    app.world_mut()
        .entity_mut(pe)
        .get_mut::<Transform>()
        .unwrap()
        .translation
        .y = -TILE * 4.0 + SPRITE_OFFSET_Y;
    step_app(&mut app, PlayerInput::default());
    assert!(app.world().get::<PlayerLife>(pe).unwrap().dead);
}

#[test]
fn up_key_on_wall_starts_knife_climb_without_wall_kick() {
    let mut grid = TerrainGrid {
        width: 8,
        height: 8,
        cells: vec![vec![0; 8]; 8],
        back: vec![vec![0; 8]; 8],
        ..default()
    };
    grid.cells[0].fill(1);
    for row in &mut grid.cells[1..7] {
        row[4] = 1; // vertical wall at x=64 (left edge 56)
    }
    // Start airborne flush against the wall with a stale high frame (> 8).
    let mut app = app_with_grid(grid, Vec2::new(51.0, 40.0));
    let pe = app
        .world_mut()
        .query_filtered::<Entity, With<Player>>()
        .single(app.world())
        .unwrap();
    app.world_mut()
        .entity_mut(pe)
        .get_mut::<Player>()
        .unwrap()
        .frame = 12;
    // Simulate pressing W/ArrowUp + Right (jump_just_pressed = true,
    // jump_button_just_pressed = false, move_y = 1.0).
    step_app(
        &mut app,
        PlayerInput {
            move_x: 1.0,
            move_y: 1.0,
            jump_just_pressed: true,
            jump_button_just_pressed: false,
            jump_held: true,
            ..Default::default()
        },
    );
    let (p, _) = player_full(&mut app);
    assert_eq!(
        p.action,
        Action::WallClimb,
        "pressing Up against a wall climbs instead of wall-kicking"
    );
    assert!(
        p.frame >= 0 && p.frame <= 1,
        "frame reset cleanly on climb entry"
    );
    assert!(
        p.last_knife_stab_y > 50.0,
        "last_knife_stab_y initialized to wall height ({})",
        p.last_knife_stab_y
    );
}

#[test]
fn indiana_pickaxe_melee_spawns_hitbox_and_breaks_adjacent_wood() {
    let mut grid = TerrainGrid {
        width: 8,
        height: 6,
        cells: vec![vec![0; 8]; 6],
        back: vec![vec![0; 8]; 6],
        ..default()
    };
    grid.cells[0].fill(1);
    grid.cells[1][4] = 18; // wooden block at x=64 (left edge 56), HP=3
    let hp = TerrainHealth::from_grid(&grid);
    let mut app = app_with_grid(grid, Vec2::new(48.0, 8.0));
    app.insert_resource(ActiveBroDef(bro_defs::BROS[12]));
    app.insert_resource(hp);
    app.insert_resource(crate::terrain::TerrainDirty::default());
    app.add_message::<Sfx>();
    let pe = app
        .world_mut()
        .query_filtered::<Entity, With<Player>>()
        .single(app.world())
        .unwrap();
    app.world_mut()
        .entity_mut(pe)
        .insert(PlayerMelee::default());

    // Trigger the melee (`V`) and step past the strike frame.
    step_app(
        &mut app,
        PlayerInput {
            melee_just_pressed: true,
            ..Default::default()
        },
    );
    for _ in 0..13 {
        step_app(&mut app, PlayerInput::default());
    }
    assert_eq!(
        app.world_mut().query::<&Bullet>().iter(app.world()).count(),
        1,
        "the pickaxe spawns a wide hitbox"
    );
    assert_eq!(
        app.world().resource::<TerrainGrid>().raw(4, 1),
        0,
        "the pickaxe breaks adjacent 3-HP wood block"
    );
    assert!(app.world().resource::<crate::terrain::TerrainDirty>().0);
}

/// Indiana on the floor next to a block whose face is `gap` px in front of him.
/// Returns the damage of one swing and the gun cells it draws.
fn swing_pickaxe_at_wall(
    gap: f32,
    setup: impl Fn(&mut App, Vec2),
) -> (i32, std::collections::BTreeSet<(usize, usize)>) {
    const HP: i32 = 40;
    const COL: usize = 6;
    let mut app = bro_app(12);
    app.world_mut().resource_mut::<TerrainGrid>().cells[1][COL] = 2;
    app.world_mut().resource_mut::<TerrainHealth>().hp[1][COL] = HP;
    let feet = Vec2::new(COL as f32 * TILE - TILE * 0.5 - gap, 8.0);
    let mut q = app
        .world_mut()
        .query_filtered::<&mut Transform, (With<Player>, Without<GunVisual>)>();
    q.single_mut(app.world_mut()).unwrap().translation =
        feet.extend(Z_PLAYER) + Vec3::Y * SPRITE_OFFSET_Y;
    setup(&mut app, feet);
    step_app(&mut app, PlayerInput::default());
    let mut cells = std::collections::BTreeSet::new();
    step_app(&mut app, press_melee());
    for _ in 0..22 {
        step_app(&mut app, PlayerInput::default());
        let world = app.world_mut();
        let gun = world
            .query_filtered::<&Sprite, With<GunVisual>>()
            .single(world)
            .unwrap();
        let min = gun.rect.unwrap().min / BODY_SIZE;
        cells.insert((min.x as usize, min.y as usize));
    }
    (
        HP - app.world().resource::<TerrainHealth>().hp[1][COL],
        cells,
    )
}

#[test]
fn indiana_pickaxe_hits_one_unit_for_four() {
    // `HitClosestUnit(4, 14 x 24)` around `(X + 8, Y + 8)`.
    let mut app = bro_app(12);
    step_app(&mut app, PlayerInput::default());
    let feet = player_state(&mut app).0;
    let near = spawn_mook(&mut app, feet + Vec2::new(28.0, 0.0), 10);
    let same = spawn_mook(&mut app, feet + Vec2::new(28.0, 0.0), 10);
    let behind = spawn_mook(&mut app, feet + Vec2::new(-16.0, 0.0), 10);
    let far = spawn_mook(&mut app, feet + Vec2::new(32.0, 0.0), 10);
    step_app(&mut app, press_melee());
    run_for(&mut app, 0.4, PlayerInput::default());
    let hp = |mook| {
        app.world()
            .get::<crate::doodads::MookExtra>(mook)
            .unwrap()
            .hp
    };
    let mut pair = [hp(near), hp(same)];
    pair.sort();
    assert_eq!(pair, [6, 10]);
    assert_eq!([hp(behind), hp(far)], [10, 10]);
}

#[test]
fn indiana_pickaxe_digs_with_eight_damage_and_the_common_two() {
    // `DamageGround(8, range 8)` at `X + 16`, then `TryMeleeTerrain`.
    let (damage, cells) = swing_pickaxe_at_wall(8.0, |_, _| {});
    assert_eq!(damage, 10);
    // A hit in front leaves the pickaxe in the wall: gun row 1.
    assert!(cells.contains(&(19, 0)), "{cells:?}");
    assert!(cells.contains(&(20, 1)), "{cells:?}");
    assert!(!cells.contains(&(20, 0)), "{cells:?}");

    // A unit in reach shortens the first probe to `X + 11`.
    let mook = |app: &mut App, feet: Vec2| {
        spawn_mook(app, feet + Vec2::new(10.0, 0.0), 10);
    };
    assert_eq!(swing_pickaxe_at_wall(18.0, |_, _| {}).0, 10);
    let (damage, cells) = swing_pickaxe_at_wall(18.0, mook);
    assert_eq!(damage, 2);
    assert!(cells.contains(&(20, 0)), "{cells:?}");
}

#[test]
fn bullets_erode_and_destroy_dirt_and_bridge_blocks() {
    use std::time::Duration;
    let mut grid = TerrainGrid {
        width: 8,
        height: 5,
        cells: vec![vec![0; 8]; 5],
        back: vec![vec![0; 8]; 5],
        ..default()
    };
    grid.cells[1][4] = 1; // dirt (HP = 4)
    grid.cells[2][4] = 4; // bridge (HP = 3)
    let hp = TerrainHealth::from_grid(&grid);
    let mut app = App::new();
    app.add_message::<Explosion>();
    app.add_message::<FlashStun>();
    app.add_message::<Sfx>();
    app.add_message::<VfxEvent>();
    app.insert_resource(Time::<()>::default());
    app.insert_resource(grid);
    app.insert_resource(hp);
    app.insert_resource(crate::terrain::TerrainDirty::default());
    app.add_systems(
        Update,
        (
            |mut time: ResMut<Time>| {
                time.advance_by(Duration::from_secs_f64(1.0 / 60.0));
            },
            update_bullets,
        )
            .chain(),
    );
    let shoot = |app: &mut App, y: f32| {
        app.world_mut().spawn((
            Bullet {
                vel: Vec2::new(400.0, 0.0),
                life: 0.45,
                anim_time: 0.0,
                def: bro_defs::BROS[0].projectile, // damage = 1
                pierce_left: 1,
                hit_cooldown: 0.0,
            },
            Sprite::default(),
            Transform::from_xyz(50.0, y, 0.0),
        ));
        for _ in 0..3 {
            app.update();
        }
    };
    // 3 bullets chip dirt (HP 4 -> 1), 4th destroys it.
    for _ in 0..3 {
        shoot(&mut app, 16.0);
    }
    assert_eq!(app.world().resource::<TerrainGrid>().raw(4, 1), 1);
    shoot(&mut app, 16.0);
    assert_eq!(app.world().resource::<TerrainGrid>().raw(4, 1), 0);
    // 3 bullets destroy bridge (HP = 3).
    for _ in 0..3 {
        shoot(&mut app, 32.0);
    }
    assert_eq!(app.world().resource::<TerrainGrid>().raw(4, 2), 0);
    assert!(app.world().resource::<crate::terrain::TerrainDirty>().0);
}

#[test]
fn unique_bro_specials_replace_generic_grenade() {
    // Brommando (id=1) fires a 5-rocket staggered barrage, NOT a grenade.
    let mut app = flat_test_app();
    app.insert_resource(ActiveBroDef(bro_defs::BROS[1]));
    app.insert_resource(ActiveSpecialBuffs::default());
    app.insert_resource(TimeSlow::default());
    app.add_message::<Explosion>();
    app.add_systems(Update, update_special_buffs.after(update_player));
    step_app(
        &mut app,
        PlayerInput {
            special_just_pressed: true,
            ..Default::default()
        },
    );
    for _ in 0..50 {
        step_app(&mut app, PlayerInput::default());
    }
    assert_eq!(
        app.world_mut()
            .query::<&Grenade>()
            .iter(app.world())
            .count(),
        0,
        "Brommando special does not throw a generic grenade"
    );
    assert_eq!(
        app.world_mut().query::<&Bullet>().iter(app.world()).count(),
        5,
        "Brommando special fires a 5-rocket staggered salvo"
    );

    // TimeBro (id=19) activates bullet-time TimeSlow (2.0 s at FL4;
    // TimeBroVanDamme.cs:138, HeroController.cs:2130-2135).
    app.insert_resource(ActiveBroDef(bro_defs::BROS[19]));
    step_app(
        &mut app,
        PlayerInput {
            special_just_pressed: true,
            ..Default::default()
        },
    );
    for _ in 0..20 {
        step_app(&mut app, PlayerInput::default());
    }
    let ts_timer = app.world().resource::<TimeSlow>().timer;
    assert!(
        ts_timer > 1.5 && ts_timer <= 2.0,
        "TimeBro activates 2.0 s slow-motion (TimeBroVanDamme.cs:138), got {ts_timer}"
    );

    // Brocketeer (id=27) ground special launches upward (`yI = 300` + `BlastOff`
    // `+100`) before entering downward dive (`TheBrocketeer.cs:313-333, 390-444`).
    app.insert_resource(ActiveBroDef(bro_defs::BROS[27]));
    step_app(
        &mut app,
        PlayerInput {
            special_just_pressed: true,
            ..Default::default()
        },
    );
    let mut peak_y = 0.0_f32;
    for _ in 0..25 {
        step_app(&mut app, PlayerInput::default());
        peak_y = peak_y.max(player_state(&mut app).0.y);
    }
    assert!(
        peak_y > 40.0,
        "Brocketeer ground special launches high (peak_y={peak_y}) (TheBrocketeer.cs:324, 139)"
    );
}

#[test]
fn all_48_bros_have_authentic_specials_and_extracted_sprites() {
    let root = crate::assets::local_assets_dir();
    if !root.join("special/0.rgba").exists() {
        return;
    }
    assert_eq!(bro_defs::BROS.len(), 48);
    for b in bro_defs::BROS {
        assert_ne!(
            b.special.class, "None",
            "bro {} ({}) must have a real special class",
            b.id, b.name
        );
        if let Some(rel) = b.special.sprite {
            let (w, h, _) = crate::assets::read_rgba_file(&root.join(rel))
                .unwrap_or_else(|e| panic!("missing special sprite for {}: {e}", b.name));
            assert!(w > 0 && h > 0);
        }
    }
    for aux in [
        "bros/10_metal_body.rgba",
        "bros/10_metal_gun.rgba",
        "props/avatar_10_metal.rgba",
        "props/avatar_13_bloody.rgba",
        "special/25_teargas.rgba",
        "bros/20_gun_disarmed.rgba",
        "bros/21_gun_cooking.rgba",
        "bros/25_balaclava.rgba",
        "bros/26_stealth_body.rgba",
        "bros/26_stealth_gun.rgba",
        "bros/26_cannon.rgba",
        "bros/26_ring.rgba",
        "bros/26_glitch.rgba",
        "bros/26_target.rgba",
        "bros/26_symbols.rgba",
        "bros/28_gun_disarmed.rgba",
        "bros/38_bloody.rgba",
        "bros/38_mouth.rgba",
        "bros/38_mouth_bloody.rgba",
        "bros/38_mouth_gun.rgba",
        "bros/38_teleport_in.rgba",
        "bros/39_halo.rgba",
        "bros/39_viscera.rgba",
        "bros/40_guitar.rgba",
        "bros/40_campa.rgba",
        "bros/40_campa_guitar.rgba",
        "bros/40_quino.rgba",
        "bros/40_quino_guitar.rgba",
    ] {
        let (w, h, _) = crate::assets::read_rgba_file(&root.join(aux))
            .unwrap_or_else(|e| panic!("missing auxiliary special texture {aux}: {e}"));
        assert!(w > 0 && h > 0);
    }
}

#[test]
fn authentic_special_mechanics_turkey_boomerang_telefrag_rc_buggy_and_bond() {
    let mut app = flat_test_app();
    app.insert_resource(ActiveSpecialBuffs::default());
    app.insert_resource(crate::flow::ScreenFlash::default());
    app.add_message::<Explosion>();
    app.add_message::<FlashStun>();
    app.add_message::<FreezePulse>();
    app.add_systems(
        Update,
        (
            update_special_retriggers.before(update_player),
            update_bullets.after(update_player),
            update_grenades.after(update_player),
            update_rc_cars.after(update_player),
            update_teleport_fx.after(update_player),
        ),
    );

    // 1. MacBrover (5): throws Turkey decoy, 2nd press detonates it early without spending extra ammo.
    app.insert_resource(ActiveBroDef(bro_defs::BROS[5]));
    let pe = app
        .world_mut()
        .query_filtered::<Entity, With<Player>>()
        .single(app.world())
        .unwrap();
    app.world_mut().get_mut::<Player>(pe).unwrap().special_ammo = 3;
    step_app(
        &mut app,
        PlayerInput {
            special_just_pressed: true,
            ..Default::default()
        },
    );
    for _ in 0..18 {
        step_app(&mut app, PlayerInput::default());
    }
    assert_eq!(app.world().get::<Player>(pe).unwrap().special_ammo, 2);
    assert_eq!(
        app.world_mut()
            .query::<&Grenade>()
            .iter(app.world())
            .filter(|g| g.def.class == "SachelPackTurkey")
            .count(),
        1,
        "MacBrover spawns a SachelPackTurkey grenade decoy"
    );
    step_app(
        &mut app,
        PlayerInput {
            special_just_pressed: true,
            ..Default::default()
        },
    );
    assert_eq!(
        app.world_mut()
            .query::<&Grenade>()
            .iter(app.world())
            .count(),
        0,
        "2nd Special press detonates MacBrover's turkey immediately"
    );
    assert_eq!(
        app.world().get::<Player>(pe).unwrap().special_ammo,
        2,
        "detonating turkey does not spend extra ammo"
    );

    // 2. Snake (9): 2nd Special press flips off then teleports to active HologramDecoy!
    app.insert_resource(ActiveBroDef(bro_defs::BROS[9]));
    app.world_mut().spawn((
        HologramDecoy { timer: 4.0 },
        Transform::from_xyz(180.0, 48.0, 0.0),
    ));
    step_app(
        &mut app,
        PlayerInput {
            special_just_pressed: true,
            ..Default::default()
        },
    );
    // Step through flipping-off taunt (4 * 0.075s = 0.30s) + 0.75s hologram fade!
    for _ in 0..75 {
        step_app(&mut app, PlayerInput::default());
    }
    let snake_x = app.world().get::<Transform>(pe).unwrap().translation.x;
    assert!(
        (snake_x - 180.0).abs() < 2.0,
        "Snake teleports directly to active hologram decoy (x={snake_x})"
    );

    // 3. BroMax (23) boomerang throw, apex hold, return, catch, and drop physics
    // (`BroMax.cs:14-67`, `Boomerang.cs:111-161, 425-443`) are now covered by
    // `bro_max_boomerang_catch_returns_ammo` and `bro_max_missed_boomerang_drops_behind_the_start`.

    // 4. SethBrondle (38): TeleFrag blinks 80 px forward with camera lerp and no terrain explosion
    // (`BrondleFly.cs:257-349`: direct unit telefrag damage, not an explosion).
    app.insert_resource(ActiveBroDef(bro_defs::BROS[38]));
    app.world_mut().get_mut::<Player>(pe).unwrap().special_ammo = 6;
    let before_x = player_state(&mut app).0.x;
    app.world_mut()
        .resource_mut::<Messages<Explosion>>()
        .clear();
    step_app(
        &mut app,
        PlayerInput {
            special_just_pressed: true,
            ..Default::default()
        },
    );
    let mut saw_tele_boom = false;
    for _ in 0..18 {
        step_app(&mut app, PlayerInput::default());
        if app
            .world_mut()
            .resource_mut::<Messages<Explosion>>()
            .drain()
            .next()
            .is_some()
        {
            saw_tele_boom = true;
        }
    }
    let after_x = player_state(&mut app).0.x;
    assert!(
        (after_x - (before_x + 80.0)).abs() <= 2.0,
        "SethBrondle TeleFrag teleports 80 px forward ({before_x} -> {after_x}) (BrondleFly.cs:269-270)"
    );
    assert!(
        !saw_tele_boom,
        "TeleFrag does not emit a terrain Explosion (BrondleFly.cs:257-349)"
    );
    assert_eq!(
        app.world().get::<Player>(pe).unwrap().special_ammo,
        5,
        "80 px TeleFrag spends 1 ammo (BrondleFly.cs:325-328)"
    );

    // 5. BronnarJensen (43): spawns player-driven RC explosive buggy (`BronnarJensen.cs:24-74, 114-142`).
    app.insert_resource(ActiveBroDef(bro_defs::BROS[43]));
    app.world_mut().get_mut::<Player>(pe).unwrap().special_ammo = 3;
    step_app(
        &mut app,
        PlayerInput {
            special_just_pressed: true,
            ..Default::default()
        },
    );
    for _ in 0..10 {
        step_app(&mut app, PlayerInput::default());
    }
    let car_x0 = app
        .world_mut()
        .query::<(&RemoteControlCar, &Transform)>()
        .iter(app.world())
        .next()
        .expect("BronnarJensen spawns RC buggy")
        .1
        .translation
        .x;
    for _ in 0..15 {
        step_app(
            &mut app,
            PlayerInput {
                move_x: 1.0,
                ..Default::default()
            },
        );
    }
    let car_x1 = app
        .world_mut()
        .query::<(&RemoteControlCar, &Transform)>()
        .iter(app.world())
        .next()
        .expect("RC buggy still driving")
        .1
        .translation
        .x;
    assert!(
        car_x1 > car_x0 + 15.0,
        "RC buggy drives forward along terrain when Right is held (BronnarJensen.cs:114-142)"
    );
    // Clear BronnarJensen state before switching to DoubleBroSeven (simulates `apply_bro_switch`).
    app.world_mut()
        .resource_mut::<ActiveSpecialBuffs>()
        .clear_modes();
    step_app(&mut app, PlayerInput::default());
    assert_eq!(
        app.world_mut()
            .query::<&RemoteControlCar>()
            .iter(app.world())
            .count(),
        0,
        "bro switch clears car handle and despawns live RC car"
    );

    // 6. DoubleBroSeven (25): ammo selects Martini (4), Jetpack (3), Laser (2),
    // Balaclava (1) in order (`DoubleBroSeven.cs:327`, `DoubleBroSevenSpecialType.cs:1-10`).
    app.insert_resource(ActiveBroDef(bro_defs::BROS[25]));
    app.world_mut().get_mut::<Player>(pe).unwrap().special_ammo = 4;
    for (expected_gadget, wait_steps, expected_ammo) in [
        (
            crate::player::bros::double_bro_seven::Gadget::Martini,
            55,
            3u8,
        ),
        (
            crate::player::bros::double_bro_seven::Gadget::Jetpack,
            150,
            2u8,
        ),
        (
            crate::player::bros::double_bro_seven::Gadget::Laser,
            120,
            1u8,
        ),
        (
            crate::player::bros::double_bro_seven::Gadget::Balaclava,
            25,
            0u8,
        ),
    ] {
        step_app(
            &mut app,
            PlayerInput {
                special_just_pressed: true,
                ..Default::default()
            },
        );
        assert_eq!(
            app.world()
                .resource::<ActiveSpecialBuffs>()
                .double_bro_seven
                .gadget,
            expected_gadget
        );
        for _ in 0..wait_steps {
            step_app(&mut app, PlayerInput::default());
        }
        assert_eq!(
            app.world().get::<Player>(pe).unwrap().special_ammo,
            expected_ammo
        );
    }
}

#[test]
fn e2e_real_level1a_chew_1tile_tunnel_through_cliff_and_walk_through() {
    let path = crate::assets::local_assets_dir().join("levels/level1a.full");
    let Ok(text) = std::fs::read_to_string(&path) else {
        return;
    };
    let level = crate::level::parse_level(&text).expect("level1a parses");
    let grid = TerrainGrid::from_level(&level);
    let hp = TerrainHealth::from_grid(&grid);
    // Start just before the Level1a dirt cliff (col 22, row 10 top y=168).
    let mut app = app_with_grid(grid, Vec2::new(22.0 * TILE, 168.0));
    app.insert_resource(hp);
    app.insert_resource(crate::terrain::TerrainDirty::default());
    app.add_message::<Explosion>();
    app.add_message::<FlashStun>();
    app.add_systems(Update, update_bullets.after(update_player));

    // Hold Right + Fire: Rambro must chew a 1-tile tunnel through cols 23..=38
    // and walk all the way through to the checkpoint clearing at col 40+!
    for i in 0..520 {
        step_app(
            &mut app,
            PlayerInput {
                move_x: 1.0,
                fire_held: true,
                fire_just_pressed: i == 0,
                ..Default::default()
            },
        );
    }
    let (pos, grounded, _) = player_state(&mut app);
    assert!(
        pos.x > 39.0 * TILE,
        "Rambro must chew through the 16-tile dirt cliff and emerge at col 40+ (got x={:.1}, col={:.1})",
        pos.x,
        pos.x / TILE
    );
    assert!(
        grounded,
        "standing cleanly on the floor after exiting tunnel"
    );
}

#[test]
fn e2e_real_level1a_knife_climb_first_cliff_to_ladder() {
    let path = crate::assets::local_assets_dir().join("levels/level1a.full");
    let Ok(text) = std::fs::read_to_string(&path) else {
        return;
    };
    let level = crate::level::parse_level(&text).expect("level1a parses");
    let grid = TerrainGrid::from_level(&level);
    // Stand at col 22 on row 10 (y=168), jump against the 6-tile cliff at col 23 (rows 11..16, top y=264).
    let mut app = app_with_grid(grid, Vec2::new(22.0 * TILE, 168.0));
    // Settle onto ground first.
    for _ in 0..4 {
        step_app(&mut app, PlayerInput::default());
    }
    // Jump into the cliff face while holding Right + Up.
    step_app(
        &mut app,
        PlayerInput {
            move_x: 1.0,
            move_y: 1.0,
            jump_just_pressed: true,
            jump_button_just_pressed: false,
            jump_held: true,
            ..Default::default()
        },
    );
    let mut max_y = 168.0_f32;
    for _ in 0..260 {
        step_app(
            &mut app,
            PlayerInput {
                move_x: 1.0,
                move_y: 1.0,
                jump_held: true,
                ..Default::default()
            },
        );
        let (pos, _, _) = player_state(&mut app);
        max_y = max_y.max(pos.y);
        if pos.y >= 263.5 && pos.x >= 23.0 * TILE {
            break;
        }
    }
    let (pos, _, _) = player_state(&mut app);
    assert!(
        max_y >= 263.5,
        "knife wall-climb must scale the 6-tile cliff to y=264 (max_y={max_y:.1}, final={pos:?})"
    );
}

#[test]
fn e2e_real_level1a_fortress_ladders_reach_satan_roof() {
    let path = crate::assets::local_assets_dir().join("levels/level1a.full");
    let Ok(text) = std::fs::read_to_string(&path) else {
        return;
    };
    let level = crate::level::parse_level(&text).expect("level1a parses");
    let grid = TerrainGrid::from_level(&level);
    // Verify each fortress ladder climbs cleanly onto its upper platform:
    // c57 (rows 18..20 -> y=328), c46 (rows 21..23 -> y=376), c60 (rows 24..26 -> y=424 Satan roof).
    for (col, start_y, target_y, exit_left) in [
        (57.0, 280.0, 328.0, true),
        (46.0, 328.0, 376.0, false),
        (60.0, 376.0, 424.0, true),
    ] {
        let mut app = app_with_grid(grid.clone(), Vec2::new(col * TILE, start_y));
        for _ in 0..80 {
            step_app(&mut app, hold(true, false, false, false));
        }
        let mut landed = false;
        for _ in 0..140 {
            step_app(&mut app, hold(true, false, exit_left, !exit_left));
            let (pos, grounded, on_ladder) = player_state(&mut app);
            if grounded && !on_ladder && (pos.y - target_y).abs() < 0.5 {
                landed = true;
                break;
            }
        }
        assert!(
            landed,
            "ladder col {col} must step cleanly onto floor y={target_y}"
        );
    }
}

#[test]
fn shotgun_spread_and_bullet_grazing_chip_above_and_below() {
    let mut grid = TerrainGrid {
        width: 10,
        height: 8,
        cells: vec![vec![0; 10]; 8],
        back: vec![vec![0; 10]; 8],
        ..default()
    };
    grid.cells[0].fill(1);
    grid.cells[1].fill(1);
    for row in &mut grid.cells[2..=5] {
        row[5..=8].fill(1);
    }
    let hp = TerrainHealth::from_grid(&grid);
    // Stand on top of row 1 (y = 24.0), shooting right into the dirt wall at col 5.
    let mut app = app_with_grid(grid, Vec2::new(2.0 * TILE, 24.0));
    app.insert_resource(hp);
    app.insert_resource(crate::terrain::TerrainDirty::default());
    app.insert_resource(crate::terrain::PendingBlockCollapse::default());
    app.add_message::<Explosion>();
    app.add_systems(
        Update,
        (
            update_bullets.after(update_player),
            crate::terrain::update_block_collapse.after(update_bullets),
        ),
    );

    // 1. Brodell Walker (id=3) fires a 5-pellet vertical shotgun spread.
    app.insert_resource(ActiveBroDef(bro_defs::BROS[3]));
    for i in 0..4 {
        step_app(
            &mut app,
            PlayerInput {
                fire_held: true,
                fire_just_pressed: i == 0,
                ..Default::default()
            },
        );
    }
    let pellets = app.world_mut().query::<&Bullet>().iter(app.world()).count();
    assert!(
        pellets >= 5,
        "Brodell Walker fires a multi-pellet shotgun fan (got {pellets})"
    );

    // 2. Sustained rifle fire (Rambro) into the wall chews chunks both on
    // the aim row (row 2) AND grazes/crumbles adjacent rows (row 1 or row 3).
    app.insert_resource(ActiveBroDef(bro_defs::BROS[0]));
    for _ in 0..90 {
        step_app(
            &mut app,
            PlayerInput {
                fire_held: true,
                ..Default::default()
            },
        );
    }
    let g = app.world().resource::<TerrainGrid>();
    let hp_res = app.world().resource::<TerrainHealth>();
    assert_eq!(g.raw(5, 2), 0, "aim row dirt at (5, 2) destroyed");
    let neighbor_affected = g.raw(5, 3) == 0
        || g.raw(5, 1) == 0
        || hp_res.hp[3][5] < crate::terrain::initial_cell_hp(1)
        || hp_res.hp[1][5] < crate::terrain::initial_cell_hp(1);
    assert!(
        neighbor_affected,
        "sustained fire must also chip/crumble cells above or below the aim line"
    );
}

#[test]
fn indiana_whip_windup_wall_clip_deflect_and_terrain_chip() {
    // Dirt floor on rows 0..=1, solid dirt wall at col 5 (x=80, left face x=72)
    // on rows 2..=5. Indiana stands at col 2 (x=32, y=24), 40 px from the wall.
    let mut grid = TerrainGrid {
        width: 10,
        height: 8,
        cells: vec![vec![0; 10]; 8],
        back: vec![vec![0; 10]; 8],
        ..default()
    };
    grid.cells[0].fill(1);
    grid.cells[1].fill(1);
    for row in &mut grid.cells[2..=5] {
        row[5..=8].fill(1);
    }
    let hp = TerrainHealth::from_grid(&grid);
    let init_hp = hp.hp[2][5];
    let mut app = app_with_grid(grid, Vec2::new(2.0 * TILE, 24.0));
    app.insert_resource(ActiveBroDef(bro_defs::BROS[12]));
    app.insert_resource(ActiveSpecialBuffs::default());
    app.insert_resource(hp);
    app.insert_resource(crate::terrain::TerrainDirty::default());
    app.insert_resource(crate::terrain::PendingBridgeCollapse::default());
    app.insert_resource(crate::terrain::PendingBlockCollapse::default());
    app.insert_resource(CameraShake::default());
    app.add_message::<FlashStun>();
    app.add_message::<Sfx>();
    app.add_message::<VfxEvent>();
    let pe = app
        .world_mut()
        .query_filtered::<Entity, With<Player>>()
        .single(app.world())
        .unwrap();
    app.world_mut()
        .entity_mut(pe)
        .insert(PlayerMelee::default());
    app.add_systems(Update, update_special_buffs.after(update_player));
    app.world_mut()
        .spawn((GunVisual, Sprite::default(), Transform::default()));

    // Let Indiana settle grounded on row 1 (y=24).
    for _ in 0..8 {
        step_app(&mut app, PlayerInput::default());
    }
    let (p_start, _) = player_full(&mut app);
    assert!(p_start.grounded);

    // Spawn an incoming enemy bullet halfway between Indiana and the wall.
    let ebullet = app
        .world_mut()
        .spawn((
            crate::doodads::EnemyBullet {
                vel: Vec2::new(-180.0, 0.0),
                life: 1.0,
            },
            Transform::from_xyz(56.0, 32.0, Z_BULLET),
        ))
        .id();

    // Press Fire (2 ticks to clear `GUN_ANIM_STEP` pre-warm) -> enters 8-frame 64×64 whip windup.
    for i in 0..3 {
        step_app(
            &mut app,
            PlayerInput {
                fire_held: true,
                fire_just_pressed: i == 0,
                ..Default::default()
            },
        );
    }
    let b_wind = app.world().resource::<ActiveSpecialBuffs>();
    assert_eq!(b_wind.whip_phase, WhipPhase::Windup);
    assert!(b_wind.whip_gun_frame >= 6);
    let gun_sprite = app
        .world_mut()
        .query_filtered::<&Sprite, With<GunVisual>>()
        .single(app.world())
        .unwrap();
    let rect = gun_sprite.rect.expect("whip windup sets 64x64 rect");
    assert!(
        (rect.height() - 64.0).abs() < 0.01 && (rect.min.y - 64.0).abs() < 0.01,
        "whip windup uses y=64..128 64x64 row from 12_gun.rgba (got {rect:?})"
    );

    // Advance through frames 7 -> 0 (0.16s = ~10 frames at 1/60s) to trigger
    // `StartWhip` (frame 2) and `UseWhip` (frame 0).
    let mut saw_whip_hitboxes = false;
    let mut max_hitbox_x = 0.0_f32;
    for _ in 0..14 {
        step_app(&mut app, PlayerInput::default());
        for (bul, tf) in app
            .world_mut()
            .query::<(&Bullet, &Transform)>()
            .iter(app.world())
        {
            if bul.def.damage == 5 {
                saw_whip_hitboxes = true;
                max_hitbox_x = max_hitbox_x.max(tf.translation.x);
            }
        }
    }

    let b_end = app.world().resource::<ActiveSpecialBuffs>();
    assert_eq!(b_end.whip_phase, WhipPhase::Inactive);
    assert_eq!(b_end.whip_hit_cell, Some((5, 2)));
    assert!(
        b_end.whip_hit_point.x <= 73.0,
        "whip raycast must clip at wall face x=72 (got x={})",
        b_end.whip_hit_point.x
    );
    assert!(saw_whip_hitboxes, "whip crack spawns damage=5 hitboxes");
    assert!(
        max_hitbox_x <= 73.0,
        "whip hitboxes must not pierce past the wall (max_x={max_hitbox_x})"
    );
    let hp_after = app.world().resource::<TerrainHealth>().hp[2][5];
    assert_eq!(
        hp_after,
        init_hp - 2,
        "whip crack deals exact damage=2 to struck terrain cell"
    );
    // Enemy bullet in the whip span was deflected by `update_special_buffs`
    // (despawned as an enemy bullet and replaced by a reflected friendly bullet)!
    assert!(
        app.world()
            .get::<crate::doodads::EnemyBullet>(ebullet)
            .is_none(),
        "whip crack must deflect (despawn) incoming enemy bullets along the whip span"
    );
    assert!(
        app.world_mut()
            .query::<&Bullet>()
            .iter(app.world())
            .any(|b| b.vel.x > 100.0 && b.def.damage != 5),
        "deflected enemy bullet spawns a reflected player projectile"
    );
}

#[test]
fn indiana_midair_whip_grapples_ceiling_swings_and_launches_on_release() {
    // Open canyon: floor on row 0, overhead ceiling block at col 6, row 7 (x=96, y=112).
    let mut grid = TerrainGrid {
        width: 14,
        height: 10,
        cells: vec![vec![0; 14]; 10],
        back: vec![vec![0; 14]; 10],
        ..default()
    };
    grid.cells[0].fill(1);
    grid.cells[7][5..=8].fill(1);
    // Start Indiana airborne at (x=48, y=56), below and left of the ceiling ledge.
    let mut app = app_with_grid(grid, Vec2::new(48.0, 56.0));
    app.insert_resource(ActiveBroDef(bro_defs::BROS[12]));
    app.insert_resource(ActiveSpecialBuffs::default());
    app.insert_resource(CameraShake::default());
    app.add_message::<Sfx>();
    app.add_message::<VfxEvent>();
    app.add_systems(Update, update_special_buffs.after(update_player));
    app.world_mut()
        .spawn((GunVisual, Sprite::default(), Transform::default()));

    // Hold Fire in mid-air -> windup reaches frame 2 -> TryAttachToBlock latches onto ceiling!
    let mut attached = false;
    for i in 0..16 {
        step_app(
            &mut app,
            PlayerInput {
                fire_held: true,
                fire_just_pressed: i == 0,
                move_x: 1.0,
                ..Default::default()
            },
        );
        if app.world().resource::<ActiveSpecialBuffs>().whip_phase == WhipPhase::Attached {
            attached = true;
            break;
        }
    }
    assert!(
        attached,
        "mid-air Fire below overhead ceiling must latch Indiana's whip"
    );
    let (x_at_attach, y_at_attach) = {
        let (pos, _, _) = player_state(&mut app);
        (pos.x, pos.y)
    };
    let anchor_cell = app
        .world()
        .resource::<ActiveSpecialBuffs>()
        .whip_hit_cell
        .expect("attached whip tracks anchor cell");
    assert_eq!(anchor_cell.1, 7, "latched onto ceiling row 7");

    // Keep holding Fire + Right to swing across the gap for ~0.45s.
    for _ in 0..27 {
        step_app(
            &mut app,
            PlayerInput {
                fire_held: true,
                move_x: 1.0,
                ..Default::default()
            },
        );
    }
    assert_eq!(
        app.world().resource::<ActiveSpecialBuffs>().whip_phase,
        WhipPhase::Attached
    );
    let (pos_swing, grounded_swing, _) = player_state(&mut app);
    assert!(!grounded_swing, "Indiana stays airborne while swinging");
    assert!(
        pos_swing.x > x_at_attach + 16.0,
        "pendulum swing moves Indiana horizontally across gap (from {x_at_attach} to {})",
        pos_swing.x
    );
    assert!(
        pos_swing.y > 16.0 && (pos_swing.y - y_at_attach).abs() < 80.0,
        "whip holds Indiana suspended instead of falling to floor (y={})",
        pos_swing.y
    );

    // Release Fire -> detaches with tangential launch velocity!
    step_app(&mut app, PlayerInput::default());
    assert_eq!(
        app.world().resource::<ActiveSpecialBuffs>().whip_phase,
        WhipPhase::Inactive
    );
    let (p_launch, _) = player_full(&mut app);
    assert!(
        p_launch.vel.length() > 40.0,
        "releasing Fire launches Indiana tangentially (vel={:?})",
        p_launch.vel
    );

    // Re-attach and destroy the anchor cell -> must auto-detach!
    {
        let mut b = app.world_mut().resource_mut::<ActiveSpecialBuffs>();
        b.whip_phase = WhipPhase::Attached;
        b.whip_attach_cell = Some(anchor_cell);
        b.whip_hit_cell = Some(anchor_cell);
        b.whip_hit_point = Vec2::new(anchor_cell.0 as f32 * TILE, anchor_cell.1 as f32 * TILE);
        b.whip_range = 64.0;
    }
    let held = PlayerInput {
        fire_held: true,
        ..Default::default()
    };
    step_app(&mut app, held);
    assert_eq!(buffs(&app).whip_phase, WhipPhase::Attached);
    app.world_mut().resource_mut::<TerrainGrid>().cells[anchor_cell.1][anchor_cell.0] = 0;
    step_app(&mut app, held);
    assert_eq!(
        app.world().resource::<ActiveSpecialBuffs>().whip_phase,
        WhipPhase::Inactive,
        "destroying the anchored ceiling block must detach the whip"
    );
}

#[test]
fn indiana_magnum_special_fires_instantly_without_explosion_even_while_swinging() {
    let mut app = flat_test_app();
    app.insert_resource(ActiveBroDef(bro_defs::BROS[12]));
    app.insert_resource(ActiveSpecialBuffs::default());
    app.insert_resource(CameraShake::default());
    app.add_message::<Sfx>();
    app.add_message::<VfxEvent>();

    // Put Indiana in an active grapple swing to verify `.44 Magnum` fires
    // mid-swing without freezing or detaching!
    {
        let mut b = app.world_mut().resource_mut::<ActiveSpecialBuffs>();
        b.whip_phase = WhipPhase::Attached;
        b.whip_hit_cell = None;
        b.whip_hit_point = Vec2::new(80.0, 120.0);
        b.whip_range = 72.0;
        b.whip_angle = -0.3;
    }

    let ammo_before = player_full(&mut app).0.special_ammo;
    step_app(
        &mut app,
        PlayerInput {
            fire_held: true,
            special_just_pressed: true,
            ..Default::default()
        },
    );

    let (p, _) = player_full(&mut app);
    assert!(
        !p.using_special,
        "Indiana's .44 Magnum special fires immediately without entering grenade-throw state"
    );
    assert_eq!(p.special_ammo, ammo_before - 1);
    assert_eq!(p.gun_frame, 3, "revolver recoil frame set to 3");
    assert_eq!(
        app.world().resource::<ActiveSpecialBuffs>().whip_phase,
        WhipPhase::Attached,
        "shooting .44 Magnum mid-swing keeps whip attached"
    );
    let bullets: Vec<&Bullet> = app
        .world_mut()
        .query::<&Bullet>()
        .iter(app.world())
        .collect();
    assert_eq!(bullets.len(), 1);
    assert_eq!(bullets[0].def.damage, 15);
    assert_eq!(bullets[0].def.explode_range, 0.0);
    assert!(bullets[0].vel.x.abs() >= 799.0);
    assert!(bullets[0].pierce_left >= 8);
}

#[test]
fn dredd_lawgiver_accelerates_heat_seeks_and_ricochets_twice() {
    // Open room with floor on row 0..=1 and solid stone walls on cols 0 and 8,
    // ceiling on row 7. Dredd stands at col 2 (x=32, y=24), wall at col 8 (x=128).
    let mut grid = TerrainGrid {
        width: 10,
        height: 9,
        cells: vec![vec![0; 10]; 9],
        back: vec![vec![0; 10]; 9],
        ..default()
    };
    grid.cells[0].fill(2);
    grid.cells[1].fill(2);
    grid.cells[7].fill(2);
    for row in &mut grid.cells[2..=6] {
        row[0] = 2;
        row[8] = 2;
    }
    let hp = TerrainHealth::from_grid(&grid);
    let mut app = app_with_grid(grid, Vec2::new(2.0 * TILE, 24.0));
    app.insert_resource(ActiveBroDef(bro_defs::BROS[7]));
    app.insert_resource(ActiveSpecialBuffs::default());
    app.insert_resource(hp);
    app.insert_resource(crate::terrain::TerrainDirty::default());
    app.add_message::<Explosion>();
    app.add_message::<Sfx>();
    app.add_message::<VfxEvent>();
    app.add_systems(Update, update_bullets.after(update_player));

    for _ in 0..6 {
        step_app(&mut app, PlayerInput::default());
    }

    // 1) Fire one Lawgiver round: launches slow (`startSpeedM = 0.1` -> 32 px/s)
    //    and accelerates smoothly toward 320 px/s!
    let mut initial_speed = None;
    for i in 0..3 {
        step_app(
            &mut app,
            PlayerInput {
                fire_held: true,
                fire_just_pressed: i == 0,
                ..Default::default()
            },
        );
        if initial_speed.is_none()
            && let Some((b, _)) = app
                .world_mut()
                .query::<(&Bullet, &DreddSeekingState)>()
                .iter(app.world())
                .next()
        {
            initial_speed = Some(b.vel.length());
        }
    }
    let s0 = initial_speed.expect("Lawgiver spawns DreddSeekingState bullet");
    assert!(
        s0 < 100.0,
        "Lawgiver starts at slow 0.1x launch speed before accelerating (got {s0})"
    );

    // Let the bullet fly into the right wall (col 8, x=120) and ricochet!
    let mut saw_fast = false;
    let mut saw_bounce1 = false;
    let mut saw_bounce2 = false;
    let mut despawned_after_bounces = false;
    for _ in 0..90 {
        step_app(&mut app, PlayerInput::default());
        let found: Vec<(Vec2, u8)> = app
            .world_mut()
            .query::<(&Bullet, &DreddSeekingState)>()
            .iter(app.world())
            .map(|(b, st)| (b.vel, st.bounce_count))
            .collect();
        if let Some((vel, bc)) = found.first() {
            if vel.length() > 240.0 {
                saw_fast = true;
            }
            if *bc == 1 && vel.x < 0.0 && vel.y.abs() > 20.0 {
                saw_bounce1 = true;
            }
            if *bc == 2 {
                saw_bounce2 = true;
            }
        } else if saw_bounce2 {
            despawned_after_bounces = true;
            break;
        }
    }
    assert!(saw_fast, "Lawgiver accelerates smoothly toward 320 px/s");
    assert!(
        saw_bounce1,
        "Lawgiver ricochets off wall with diagonal deflection (`DreddBullet.HitWalls`)"
    );
    assert!(
        saw_bounce2 || despawned_after_bounces,
        "Lawgiver supports serialized maxBounceCount=2"
    );

    // 2) Heat-seeking curve toward a visible Mook above the aim line within 80 px!
    let dummy_gun = app.world_mut().spawn_empty().id();
    app.world_mut().spawn((
        crate::doodads::Mook {
            vel: Vec2::ZERO,
            facing: -1.0,
            grounded: true,
            frame: 0,
            frame_counter: 0.0,
            gun_frame: 0,
            fire_timer: 1.0,
            fire_anim: 0.0,
            alive: true,
            home_x: 92.0,
            patrol_dir: -1.0,
            gun: dummy_gun,
            stun: 0.0,
        },
        Transform::from_xyz(92.0, 68.0, 0.0),
    ));
    for i in 0..3 {
        step_app(
            &mut app,
            PlayerInput {
                fire_held: true,
                fire_just_pressed: i == 0,
                ..Default::default()
            },
        );
    }
    let mut curved_up = false;
    for _ in 0..18 {
        step_app(&mut app, PlayerInput::default());
        if app
            .world_mut()
            .query::<(&Bullet, &DreddSeekingState)>()
            .iter(app.world())
            .any(|(b, st)| st.target_pos.is_some() && b.vel.y > 40.0)
        {
            curved_up = true;
            break;
        }
    }
    assert!(
        curved_up,
        "Lawgiver curves upward toward visible Mook within 80 px (`BulletSeeking`)"
    );
}

#[test]
fn dredd_remote_rocket_4way_steer_double_speed_boost_fire_detonate_and_camera_follow() {
    let mut app = flat_test_app();
    app.insert_resource(ActiveBroDef(bro_defs::BROS[7]));
    app.insert_resource(ActiveSpecialBuffs::default());
    app.add_message::<Explosion>();
    app.add_message::<FlashStun>();
    app.add_message::<Sfx>();
    app.add_message::<VfxEvent>();
    let pe = app
        .world_mut()
        .query_filtered::<Entity, With<Player>>()
        .single(app.world())
        .unwrap();
    app.world_mut()
        .entity_mut(pe)
        .insert(PlayerMelee::default());
    app.add_systems(
        Update,
        (
            update_special_retriggers.before(update_player),
            update_special_buffs.after(update_player),
            update_bullets.after(update_special_buffs),
            follow_camera.after(update_bullets),
        ),
    );
    let cam_e = app
        .world_mut()
        .spawn((
            crate::parallax::ParallaxCamera,
            Transform::from_xyz(60.0, 60.0, 0.0),
        ))
        .id();

    let (p_start, pos_start) = player_full(&mut app);
    // Launch RemoteRocket!
    step_app(
        &mut app,
        PlayerInput {
            special_just_pressed: true,
            ..Default::default()
        },
    );
    // Advance past frame 4 so rocket spawns, then steer UP!
    for _ in 0..16 {
        step_app(
            &mut app,
            PlayerInput {
                move_y: 1.0,
                ..Default::default()
            },
        );
    }
    let (r_vel, r_life, r_range, r_dmg, r_flip) = app
        .world_mut()
        .query::<(&Bullet, &Sprite, &RemoteRocketState)>()
        .iter(app.world())
        .next()
        .map(|(b, sp, _)| (b.vel, b.life, b.def.explode_range, b.def.damage, sp.flip_x))
        .expect("RemoteRocket active with RemoteRocketState");
    assert!(
        (r_vel.x.abs() < 1.0) && (r_vel.y - 120.0).abs() < 1.0,
        "holding Up snaps RemoteRocket to exact cardinal (0, +120) (got {r_vel:?})"
    );
    assert!(r_life > 4.0 && r_range == 44.0 && r_dmg == 30 && !r_flip);

    // Bro Dredd stayed planted while steering (`controllingProjectile`).
    let (_, pos_while_steering) = player_full(&mut app);
    assert!(
        (pos_while_steering.x - pos_start.x).abs() < 1.0,
        "Dredd does not walk while steering RemoteRocket"
    );
    let _ = p_start;

    // Steer RIGHT for 25 frames so rocket flies well past Dredd and camera tracks it!
    for _ in 0..25 {
        step_app(
            &mut app,
            PlayerInput {
                move_x: 1.0,
                ..Default::default()
            },
        );
    }
    let rocket_pos = app
        .world_mut()
        .query_filtered::<&Transform, With<RemoteRocketState>>()
        .single(app.world())
        .unwrap()
        .translation
        .truncate();
    let cam_y = app.world().get::<Transform>(cam_e).unwrap().translation.y;
    assert!(
        rocket_pos.y > pos_start.y + 20.0 && cam_y > 60.0,
        "camera follows active RemoteRocket (`AddTemporaryPlayerTarget`, rocket={rocket_pos:?}, cam_y={cam_y})"
    );

    // 2nd Special press engages 2x speed boost (`SetDoubleSpeed`), caps life <= 1.0s, locks steering!
    step_app(
        &mut app,
        PlayerInput {
            special_just_pressed: true,
            move_y: -1.0,
            ..Default::default()
        },
    );
    let (b_vel, b_life, boosted) = app
        .world_mut()
        .query::<(&Bullet, &RemoteRocketState)>()
        .iter(app.world())
        .next()
        .map(|(b, st)| (b.vel, b.life, st.double_speed))
        .expect("rocket survives 2nd Special in doubleSpeed mode");
    assert!(boosted, "2nd Special triggers SetDoubleSpeed");
    assert!(
        (b_vel.length() - 240.0).abs() < 2.0 && b_vel.y.abs() < 1.0,
        "doubleSpeed locks steering and flies at 240 px/s (got {b_vel:?})"
    );
    assert!(
        b_life <= 1.01,
        "SetDoubleSpeed caps remaining life to <= 1.0s (got {b_life})"
    );

    // Pressing Fire (after elapsed > 0.56s) detonates RemoteRocket immediately and starts 0.25s post-delay!
    let _ = app
        .world_mut()
        .resource_mut::<Messages<Explosion>>()
        .drain();
    step_app(
        &mut app,
        PlayerInput {
            fire_just_pressed: true,
            fire_held: true,
            ..Default::default()
        },
    );
    let booms: Vec<Explosion> = app
        .world_mut()
        .resource_mut::<Messages<Explosion>>()
        .drain()
        .collect();
    assert_eq!(
        booms.len(),
        1,
        "Fire after 0.56s manually detonates RemoteRocket"
    );
    assert_eq!(booms[0].damage, 30);
    assert_eq!(booms[0].radius, 44.0);
    assert!(
        app.world()
            .resource::<ActiveSpecialBuffs>()
            .remote_rocket_delay
            > 0.1,
        "post-control 0.25s delay prevents Dredd from running off immediately"
    );
}

#[test]
fn dredd_tazer_melee_loops_custom_row8_sparks_stuns_and_escalates_damage() {
    let mut app = flat_test_app();
    app.insert_resource(ActiveBroDef(bro_defs::BROS[7]));
    app.insert_resource(ActiveSpecialBuffs::default());
    app.add_message::<FlashStun>();
    app.add_message::<Sfx>();
    app.add_message::<VfxEvent>();
    let pe = app
        .world_mut()
        .query_filtered::<Entity, With<Player>>()
        .single(app.world())
        .unwrap();
    app.world_mut()
        .entity_mut(pe)
        .insert(PlayerMelee::default());

    for _ in 0..8 {
        step_app(&mut app, PlayerInput::default());
    }

    // Press and hold Melee -> enters Bro Dredd's custom stun baton!
    let mut saw_row8_col25 = false;
    let mut saw_sparks = false;
    let mut saw_stun = false;
    let mut saw_shock_dmg = false;
    let mut saw_plasma_escalation = false;
    for i in 0..95 {
        step_app(
            &mut app,
            PlayerInput {
                melee_just_pressed: i == 0,
                melee_held: true,
                ..Default::default()
            },
        );
        let sp = app
            .world_mut()
            .query_filtered::<&Sprite, With<Player>>()
            .single(app.world())
            .unwrap();
        if let Some(r) = sp.rect
            && (r.min.y - 8.0 * 32.0).abs() < 0.5
            && r.min.x >= 25.0 * 32.0 - 0.5
        {
            saw_row8_col25 = true;
        }
        for ev in app.world_mut().resource_mut::<Messages<VfxEvent>>().drain() {
            if matches!(ev, VfxEvent::PlasmaTrail { .. }) {
                saw_sparks = true;
            }
        }
        if app
            .world_mut()
            .resource_mut::<Messages<FlashStun>>()
            .drain()
            .next()
            .is_some()
        {
            saw_stun = true;
        }
        for b in app.world_mut().query::<&Bullet>().iter(app.world()) {
            if b.def.damage == 1 {
                saw_shock_dmg = true;
            }
            if b.def.damage >= 6 {
                saw_plasma_escalation = true;
            }
        }
    }
    assert!(
        saw_row8_col25,
        "Bro Dredd tazer renders row 8 cols 25..31 of 7_body.rgba"
    );
    assert!(saw_sparks, "tazer emits cyan electric sparks");
    assert!(saw_stun, "tazer stuns enemies ahead");
    assert!(saw_shock_dmg, "tazer deals initial damage=1 shock pulses");
    assert!(
        saw_plasma_escalation,
        "holding tazer past 12 shocks escalates to lethal plasma damage"
    );
    assert!(
        app.world()
            .resource::<ActiveSpecialBuffs>()
            .dredd_tazer_active,
        "tazer keeps looping while melee button is held"
    );

    // Releasing Melee finishes the tazer cleanly!
    for _ in 0..10 {
        step_app(&mut app, PlayerInput::default());
    }
    assert!(
        !app.world()
            .resource::<ActiveSpecialBuffs>()
            .dredd_tazer_active,
        "releasing Melee exits tazer cleanly after shock cycles"
    );
}

#[test]
fn indiana_whip_point_blank_against_wall_never_panics() {
    // Indiana standing 6 px from a solid wall (dist < 16.0): update_whip_visual
    // must clamp safely without panicking (`min = 16.0 > max = 6.0`).
    let mut grid = TerrainGrid {
        width: 8,
        height: 6,
        cells: vec![vec![0; 8]; 6],
        back: vec![vec![0; 8]; 6],
        ..default()
    };
    grid.cells[0].fill(1);
    grid.cells[1].fill(1);
    for row in &mut grid.cells[2..=4] {
        row[3] = 1; // wall left face at x = 3*16 - 8 = 40.0
    }
    let hp = TerrainHealth::from_grid(&grid);
    // Stand Indiana right up against the wall at x = 34.0 (6 px from wall face).
    let mut app = app_with_grid(grid, Vec2::new(34.0, 24.0));
    app.insert_resource(ActiveBroDef(bro_defs::BROS[12]));
    app.insert_resource(ActiveSpecialBuffs::default());
    app.insert_resource(hp);
    app.insert_resource(crate::terrain::TerrainDirty::default());
    app.insert_resource(CameraShake::default());
    app.add_message::<FlashStun>();
    app.add_message::<Sfx>();
    app.add_message::<VfxEvent>();
    app.add_systems(Update, update_special_buffs.after(update_player));
    app.world_mut().spawn((
        IndianaWhipVisual,
        Sprite::default(),
        Transform::default(),
        Visibility::Hidden,
    ));

    for i in 0..18 {
        step_app(
            &mut app,
            PlayerInput {
                fire_held: true,
                fire_just_pressed: i == 0,
                ..Default::default()
            },
        );
    }
    let b = app.world().resource::<ActiveSpecialBuffs>();
    assert!(
        b.whip_hit_point.x <= 41.0,
        "point-blank whip clips flush at wall without panicking (hit={:?})",
        b.whip_hit_point
    );
}

#[test]
fn brade_katana_slash_damages_walls_and_deflects_with_recharging_energy() {
    // Dirt wall at col 3 (left face x=40); Brade stands at x=28 (12 px from wall).
    let mut grid = TerrainGrid {
        width: 8,
        height: 6,
        cells: vec![vec![0; 8]; 6],
        back: vec![vec![0; 8]; 6],
        ..default()
    };
    grid.cells[0].fill(1);
    grid.cells[1].fill(1);
    for row in &mut grid.cells[2..=4] {
        row[3] = 1;
    }
    let hp = TerrainHealth::from_grid(&grid);
    let init_hp = hp.hp[2][3];
    let mut app = app_with_grid(grid, Vec2::new(28.0, 24.0));
    app.insert_resource(ActiveBroDef(bro_defs::BROS[6]));
    let mut init_buffs = ActiveSpecialBuffs::default();
    init_buffs.clear_modes();
    app.insert_resource(init_buffs);
    app.insert_resource(hp);
    app.insert_resource(crate::terrain::TerrainDirty::default());
    app.insert_resource(CameraShake::default());
    app.add_message::<Sfx>();
    app.add_message::<VfxEvent>();
    app.add_systems(Update, update_special_buffs.after(update_player));

    for _ in 0..6 {
        step_app(&mut app, PlayerInput::default());
    }
    let ebullet = app
        .world_mut()
        .spawn((
            crate::doodads::EnemyBullet {
                vel: Vec2::new(-180.0, 0.0),
                life: 1.0,
            },
            Transform::from_xyz(36.0, 32.0, Z_BULLET),
        ))
        .id();

    for i in 0..4 {
        step_app(
            &mut app,
            PlayerInput {
                fire_held: true,
                fire_just_pressed: i == 0,
                ..Default::default()
            },
        );
    }

    let (p, _) = player_full(&mut app);
    assert!(p.gun_frame >= 4, "katana slash sets 6-frame gun swing");
    let hp_after = app.world().resource::<TerrainHealth>().hp[2][3];
    assert_eq!(
        hp_after,
        init_hp - 2,
        "serialized Blade.prefab groundSwordDamage=2 chips wall by 2"
    );
    assert!(
        app.world()
            .get::<crate::doodads::EnemyBullet>(ebullet)
            .is_none(),
        "katana slash consumes deflectProjectilesEnergy to deflect enemy bullets"
    );
    assert!(
        app.world()
            .resource::<ActiveSpecialBuffs>()
            .brade_deflect_energy
            < 0.1,
        "deflect energy resets on swing and recharges over time"
    );
}

#[test]
fn brade_special_dash_flies_level_carves_walls_invuln_and_spawns_afterimages() {
    // Open chasm on cols 4..=5 with a destructible dirt wall on col 6!
    let mut grid = TerrainGrid {
        width: 12,
        height: 8,
        cells: vec![vec![0; 12]; 8],
        back: vec![vec![0; 12]; 8],
        ..default()
    };
    grid.cells[0][0..=3].fill(1);
    grid.cells[1][0..=3].fill(1);
    grid.cells[0][6..=10].fill(1);
    grid.cells[1][6..=10].fill(1);
    for row in &mut grid.cells[2..=4] {
        row[6] = 1; // dirt wall (HP 4) right in Brade's dash path!
    }
    let hp = TerrainHealth::from_grid(&grid);
    let mut app = app_with_grid(grid, Vec2::new(2.0 * TILE, 24.0));
    app.insert_resource(ActiveBroDef(bro_defs::BROS[6]));
    app.insert_resource(ActiveSpecialBuffs::default());
    app.insert_resource(hp);
    app.insert_resource(crate::terrain::TerrainDirty::default());
    app.add_message::<Sfx>();
    app.add_message::<VfxEvent>();
    app.add_systems(Update, update_special_buffs.after(update_player));
    app.world_mut()
        .spawn((GunVisual, Sprite::default(), Transform::default()));
    let pe = app
        .world_mut()
        .query_filtered::<Entity, With<Player>>()
        .single(app.world())
        .unwrap();
    app.world_mut().entity_mut(pe).insert(PlayerLife::default());

    for _ in 0..6 {
        step_app(&mut app, PlayerInput::default());
    }
    let y_start = player_state(&mut app).0.y;
    let ammo_before = player_full(&mut app).0.special_ammo;

    // Press Special -> instant 0.50 s horizontal dash (`240 px/s`, no 4-frame throw delay)!
    step_app(
        &mut app,
        PlayerInput {
            special_just_pressed: true,
            ..Default::default()
        },
    );
    assert_eq!(player_full(&mut app).0.special_ammo, ammo_before - 1);
    assert!(
        app.world()
            .resource::<ActiveSpecialBuffs>()
            .brade_dash_timer
            > 0.4,
        "Brade's dash starts immediately on frame 0"
    );

    let mut saw_dash_body = false;
    let mut saw_spin_gun = false;
    let mut saw_afterimage = false;
    for _ in 0..28 {
        step_app(&mut app, PlayerInput::default());
        let body_sp = app
            .world_mut()
            .query_filtered::<&Sprite, With<Player>>()
            .single(app.world())
            .unwrap();
        if let Some(r) = body_sp.rect
            && r.min.y < 1.0
            && (r.min.x >= 23.0 * 32.0 - 0.5 && r.min.x <= 24.0 * 32.0 + 0.5)
        {
            saw_dash_body = true;
        }
        let gun_sp = app
            .world_mut()
            .query_filtered::<&Sprite, With<GunVisual>>()
            .single(app.world())
            .unwrap();
        if let Some(r) = gun_sp.rect
            && r.min.y < 1.0
            && r.min.x >= 11.0 * 32.0 - 0.5
        {
            saw_spin_gun = true;
        }
        if app
            .world_mut()
            .query::<&BradeAfterimage>()
            .iter(app.world())
            .next()
            .is_some()
        {
            saw_afterimage = true;
        }
    }

    let (pos_end, _, _) = player_state(&mut app);
    assert!(
        (pos_end.y - y_start).abs() < 1.0,
        "katana dash stays locked at constant altitude across the chasm (y_start={y_start}, y_end={})",
        pos_end.y
    );
    assert!(
        pos_end.x > 6.0 * TILE,
        "katana dash slices straight through the dirt wall at col 6 (x={})",
        pos_end.x
    );
    assert_eq!(
        app.world().resource::<TerrainGrid>().raw(6, 2),
        0,
        "dash carves destructible terrain at col 6"
    );
    assert!(
        app.world().get::<PlayerLife>(pe).unwrap().invuln >= 0.25,
        "dash maintains 0.30 s invulnerability grace"
    );
    assert!(saw_dash_body, "dash renders red-cape body cols 23..=24");
    assert!(
        saw_spin_gun,
        "dash renders spinning katana gun cols 11..=18"
    );
    assert!(saw_afterimage, "dash spawns fading BradeAfterimage ghosts");
}

#[test]
fn brade_custom_melee_throws_knife_and_chains_followup() {
    let mut app = flat_test_app();
    app.insert_resource(ActiveBroDef(bro_defs::BROS[6]));
    app.insert_resource(ActiveSpecialBuffs::default());
    app.add_message::<Sfx>();
    app.add_message::<VfxEvent>();
    let pe = app
        .world_mut()
        .query_filtered::<Entity, With<Player>>()
        .single(app.world())
        .unwrap();
    app.world_mut()
        .entity_mut(pe)
        .insert(PlayerMelee::default());

    for _ in 0..6 {
        step_app(&mut app, PlayerInput::default());
    }

    let mut saw_row6 = false;
    let mut knife_count = 0usize;
    for i in 0..24 {
        step_app(
            &mut app,
            PlayerInput {
                melee_just_pressed: i == 0 || i == 9,
                ..Default::default()
            },
        );
        let body_sp = app
            .world_mut()
            .query_filtered::<&Sprite, With<Player>>()
            .single(app.world())
            .unwrap();
        if let Some(r) = body_sp.rect
            && (r.min.y - 6.0 * 32.0).abs() < 0.5
            && r.min.x >= 25.0 * 32.0 - 0.5
        {
            saw_row6 = true;
        }
        knife_count = knife_count.max(
            app.world_mut()
                .query::<&Bullet>()
                .iter(app.world())
                .filter(|b| b.def.class == "ThrowingKnife" && b.def.damage == 3 && b.vel.x >= 249.0)
                .count(),
        );
    }
    assert!(saw_row6, "Brade custom melee renders row 6 cols 25..=31");
    assert!(
        knife_count >= 1,
        "Brade custom melee throws a 250 px/s damage=3 ThrowingKnife"
    );
}

#[test]
fn ash_boomstick_fires_2shot_5pellet_fan_then_reloads_and_ejects_two_shells() {
    let mut app = flat_test_app();
    app.insert_resource(ActiveBroDef(bro_defs::BROS[13]));
    let mut b = ActiveSpecialBuffs::default();
    b.clear_modes();
    app.insert_resource(b);
    app.add_message::<Sfx>();
    app.add_message::<VfxEvent>();

    for _ in 0..6 {
        step_app(&mut app, PlayerInput::default());
    }

    // Brief tap fires barrel 1, then `ash_auto_second` automatically fires barrel 2!
    let mut all_sfx = Vec::new();
    let mut shell_count = 0usize;
    for i in 0..55 {
        step_app(
            &mut app,
            PlayerInput {
                fire_held: i < 4,
                fire_just_pressed: i == 0,
                ..Default::default()
            },
        );
        all_sfx.extend(app.world_mut().resource_mut::<Messages<Sfx>>().drain());
        for ev in app.world_mut().resource_mut::<Messages<VfxEvent>>().drain() {
            if matches!(ev, VfxEvent::ShellCasing { .. }) {
                shell_count += 1;
            }
        }
    }

    let pellets: Vec<&Bullet> = app
        .world_mut()
        .query::<&Bullet>()
        .iter(app.world())
        .collect();
    assert_eq!(
        pellets.len(),
        10,
        "2-barrel Boomstick burst spawns exact 2x5 = 10 pellets"
    );
    assert!(
        pellets.iter().any(|p| p.vel.y > 40.0) && pellets.iter().any(|p| p.vel.y < -40.0),
        "Boomstick spreads pellets across ±50 vertical fan"
    );
    assert!(
        all_sfx.contains(&Sfx::Shotgun) && all_sfx.contains(&Sfx::Reload),
        "Boomstick plays Shotgun + delayed Reload at 0.15 s left"
    );
    assert_eq!(
        shell_count, 2,
        "reload ejects exactly 2 spent shotgun shells"
    );
}

#[test]
fn ash_chainsaw_rampage_auto_charges_shreds_walls_deflects_bullets_and_grants_post_invuln() {
    let mut grid = TerrainGrid {
        width: 12,
        height: 6,
        cells: vec![vec![0; 12]; 6],
        back: vec![vec![0; 12]; 6],
        ..default()
    };
    grid.cells[0].fill(1);
    grid.cells[1].fill(1);
    for row in &mut grid.cells[2..=4] {
        row[5] = 1; // dirt wall directly ahead in Rampage path!
    }
    let hp = TerrainHealth::from_grid(&grid);
    let mut app = app_with_grid(grid, Vec2::new(2.0 * TILE, 24.0));
    app.insert_resource(ActiveBroDef(bro_defs::BROS[13]));
    app.insert_resource(ActiveSpecialBuffs::default());
    app.insert_resource(hp);
    app.insert_resource(crate::terrain::TerrainDirty::default());
    app.add_message::<FlashStun>();
    app.add_message::<Sfx>();
    app.add_message::<VfxEvent>();
    app.add_systems(Update, update_special_buffs.after(update_player));
    app.world_mut()
        .spawn((GunVisual, Sprite::default(), Transform::default()));
    let pe = app
        .world_mut()
        .query_filtered::<Entity, With<Player>>()
        .single(app.world())
        .unwrap();
    app.world_mut().entity_mut(pe).insert(PlayerLife::default());

    for _ in 0..6 {
        step_app(&mut app, PlayerInput::default());
    }
    let x_start = player_state(&mut app).0.x;

    // Trigger Chainsaw Rampage!
    step_app(
        &mut app,
        PlayerInput {
            special_just_pressed: true,
            ..Default::default()
        },
    );
    let ebullet = app
        .world_mut()
        .spawn((
            crate::doodads::EnemyBullet {
                vel: Vec2::new(-180.0, 0.0),
                life: 1.0,
            },
            Transform::from_xyz(x_start + 30.0, 32.0, Z_BULLET),
        ))
        .id();

    let mut saw_rampage_gun = false;
    let mut saw_panic = false;
    // Release all movement keys — Ash must AUTO-CHARGE forward into & through the wall!
    for _ in 0..48 {
        step_app(&mut app, PlayerInput::default());
        let gsp = app
            .world_mut()
            .query_filtered::<&Sprite, With<GunVisual>>()
            .single(app.world())
            .unwrap();
        if let Some(r) = gsp.rect
            && r.min.y < 1.0
            && r.min.x >= 11.0 * 32.0 - 0.5
        {
            saw_rampage_gun = true;
        }
        if app
            .world_mut()
            .resource_mut::<Messages<FlashStun>>()
            .drain()
            .next()
            .is_some()
        {
            saw_panic = true;
        }
    }

    let x_after = player_state(&mut app).0.x;
    assert!(
        x_after > x_start + 50.0,
        "Chainsaw Rampage auto-charges forward without movement input (x: {x_start} -> {x_after})"
    );
    assert_eq!(
        app.world().resource::<TerrainGrid>().raw(5, 2),
        0,
        "Chainsaw Rampage carves through dirt wall at col 5"
    );
    assert!(
        app.world()
            .get::<crate::doodads::EnemyBullet>(ebullet)
            .is_none(),
        "Chainsaw Rampage deflects incoming enemy bullets"
    );
    assert!(saw_rampage_gun, "Rampage renders chainsaw gun cols 11..=17");
    assert!(saw_panic, "Rampage panics nearby Mooks");

    // Fast-forward rampage end -> grants exact 0.5 s post-rampage invulnerability!
    app.world_mut().get_mut::<PlayerLife>(pe).unwrap().invuln = 0.0;
    app.world_mut()
        .resource_mut::<ActiveSpecialBuffs>()
        .rampage_timer = 0.01;
    step_app(&mut app, PlayerInput::default());
    assert!(
        app.world().get::<PlayerLife>(pe).unwrap().invuln >= 0.45,
        "ending Chainsaw Rampage grants 0.5 s post-rampage invulnerability"
    );
}

#[test]
fn ash_custom_chainsaw_melee_ground_impale_and_jumping_slam() {
    let mut grid = TerrainGrid {
        width: 8,
        height: 6,
        cells: vec![vec![0; 8]; 6],
        back: vec![vec![0; 8]; 6],
        ..default()
    };
    grid.cells[0].fill(1);
    grid.cells[1].fill(1);
    for row in &mut grid.cells[2..=4] {
        row[3] = 1; // dirt wall (HP 4) right in front of Ash!
    }
    let hp = TerrainHealth::from_grid(&grid);
    let mut app = app_with_grid(grid, Vec2::new(28.0, 24.0));
    app.insert_resource(ActiveBroDef(bro_defs::BROS[13]));
    app.insert_resource(ActiveSpecialBuffs::default());
    app.insert_resource(hp);
    app.insert_resource(crate::terrain::TerrainDirty::default());
    app.add_message::<FlashStun>();
    app.add_message::<Sfx>();
    app.add_message::<VfxEvent>();
    let pe = app
        .world_mut()
        .query_filtered::<Entity, With<Player>>()
        .single(app.world())
        .unwrap();
    app.world_mut()
        .entity_mut(pe)
        .insert(PlayerMelee::default());

    for _ in 0..6 {
        step_app(&mut app, PlayerInput::default());
    }

    // 1) Grounded impaling chainsaw melee: row 8 cols 24..=31, destroys wall with damage=8!
    let mut saw_row8 = false;
    let mut saw_impale = false;
    for i in 0..32 {
        step_app(
            &mut app,
            PlayerInput {
                melee_just_pressed: i == 0,
                ..Default::default()
            },
        );
        let sp = app
            .world_mut()
            .query_filtered::<&Sprite, With<Player>>()
            .single(app.world())
            .unwrap();
        if let Some(r) = sp.rect
            && (r.min.y - 8.0 * 32.0).abs() < 0.5
            && r.min.x >= 24.0 * 32.0 - 0.5
        {
            saw_row8 = true;
        }
        if app
            .world_mut()
            .query::<&Bullet>()
            .iter(app.world())
            .any(|b| b.def.damage == 4)
        {
            saw_impale = true;
        }
    }
    assert!(saw_row8, "ground chainsaw melee renders row 8 cols 24..=31");
    assert!(
        saw_impale,
        "ground chainsaw melee deals damage=4 impale strikes"
    );
    assert_eq!(
        app.world().resource::<TerrainGrid>().raw(3, 2),
        0,
        "ground chainsaw TryMeleeTerrain(8) shreds adjacent dirt wall immediately"
    );

    // 2) Airborne jumping chainsaw slam: row 9 cols 24..=31!
    for _ in 0..30 {
        step_app(&mut app, PlayerInput::default());
    }
    step_app(
        &mut app,
        PlayerInput {
            jump_just_pressed: true,
            jump_held: true,
            ..Default::default()
        },
    );
    let mut saw_row9 = false;
    for i in 0..18 {
        step_app(
            &mut app,
            PlayerInput {
                jump_held: true,
                melee_just_pressed: i == 1,
                melee_held: i >= 1,
                ..Default::default()
            },
        );
        let sp = app
            .world_mut()
            .query_filtered::<&Sprite, With<Player>>()
            .single(app.world())
            .unwrap();
        if let Some(r) = sp.rect
            && (r.min.y - 9.0 * 32.0).abs() < 0.5
            && r.min.x >= 24.0 * 32.0 - 0.5
        {
            saw_row9 = true;
        }
    }
    assert!(
        saw_row9,
        "airborne chainsaw slam renders row 9 cols 24..=31"
    );
}

#[test]
fn anderbro_kungfu_punch_alternates_hands_shatters_wall_and_deflects_bullets() {
    let mut grid = TerrainGrid {
        width: 8,
        height: 6,
        cells: vec![vec![0; 8]; 6],
        back: vec![vec![0; 8]; 6],
        ..default()
    };
    grid.cells[0].fill(1);
    grid.cells[1].fill(1);
    for row in &mut grid.cells[2..=4] {
        row[3] = 1; // dirt wall (HP 4) -> one-punched by Anderbro's damage=9 punch!
    }
    let hp = TerrainHealth::from_grid(&grid);
    let mut app = app_with_grid(grid, Vec2::new(28.0, 24.0));
    app.insert_resource(ActiveBroDef(bro_defs::BROS[14]));
    app.insert_resource(ActiveSpecialBuffs::default());
    app.insert_resource(hp);
    app.insert_resource(crate::terrain::TerrainDirty::default());
    app.insert_resource(CameraShake::default());
    app.add_message::<Sfx>();
    app.add_message::<VfxEvent>();
    app.add_systems(Update, update_special_buffs.after(update_player));
    app.world_mut()
        .spawn((GunVisual, Sprite::default(), Transform::default()));

    for _ in 0..6 {
        step_app(&mut app, PlayerInput::default());
    }
    let ebullet = app
        .world_mut()
        .spawn((
            crate::doodads::EnemyBullet {
                vel: Vec2::new(-180.0, 0.0),
                life: 1.0,
            },
            Transform::from_xyz(36.0, 32.0, Z_BULLET),
        ))
        .id();

    let mut saw_right_hand = false;
    let mut saw_left_hand = false;
    for i in 0..24 {
        step_app(
            &mut app,
            PlayerInput {
                fire_held: true,
                fire_just_pressed: i == 0,
                ..Default::default()
            },
        );
        let gsp = app
            .world_mut()
            .query_filtered::<&Sprite, With<GunVisual>>()
            .single(app.world())
            .unwrap();
        if let Some(r) = gsp.rect
            && r.min.y < 1.0
        {
            if r.min.x >= 1.0 * 32.0 - 0.5 && r.min.x <= 5.0 * 32.0 + 0.5 {
                saw_left_hand = true;
            }
            if r.min.x >= 6.0 * 32.0 - 0.5 && r.min.x <= 10.0 * 32.0 + 0.5 {
                saw_right_hand = true;
            }
        }
    }

    assert_eq!(
        app.world().resource::<TerrainGrid>().raw(3, 2),
        0,
        "Anderbro's damage=9 kung-fu punch shatters adjacent dirt wall"
    );
    assert!(
        app.world()
            .get::<crate::doodads::EnemyBullet>(ebullet)
            .is_none(),
        "kung-fu punch deflects incoming enemy bullets"
    );
    assert!(
        saw_left_hand && saw_right_hand,
        "kung-fu punch alternates cols 1..=5 and cols 6..=10 (left={saw_left_hand}, right={saw_right_hand})"
    );
}

#[test]
fn anderbro_return_zone_holds_open_palm_pose_spawns_green_orb_and_reflects_bullets() {
    let mut app = flat_test_app();
    app.insert_resource(ActiveBroDef(bro_defs::BROS[14]));
    app.insert_resource(ActiveSpecialBuffs::default());
    app.add_message::<Sfx>();
    app.add_message::<VfxEvent>();
    app.add_systems(Update, update_special_buffs.after(update_player));
    app.world_mut()
        .spawn((GunVisual, Sprite::default(), Transform::default()));

    for _ in 0..6 {
        step_app(&mut app, PlayerInput::default());
    }
    step_app(
        &mut app,
        PlayerInput {
            special_just_pressed: true,
            ..Default::default()
        },
    );
    let mut saw_open_palm = false;
    let mut saw_orb = false;
    let mut saw_distortion = false;
    for _ in 0..24 {
        step_app(&mut app, PlayerInput::default());
        let gsp = app
            .world_mut()
            .query_filtered::<&Sprite, With<GunVisual>>()
            .single(app.world())
            .unwrap();
        if let Some(r) = gsp.rect
            && (r.min.y - 3.0 * 32.0).abs() < 0.5
            && r.min.x < 0.5
        {
            saw_open_palm = true;
        }
        if app
            .world_mut()
            .query::<&ReturnZoneVisual>()
            .iter(app.world())
            .next()
            .is_some()
        {
            saw_orb = true;
        }
        for ev in app.world_mut().resource_mut::<Messages<VfxEvent>>().drain() {
            if matches!(ev, VfxEvent::DistortionRing { .. }) {
                saw_distortion = true;
            }
        }
    }
    assert!(
        saw_orb,
        "ReturnZone spawns Matrix green ReturnZoneVisual orb"
    );
    assert!(
        saw_open_palm,
        "active ReturnZone holds Neo's row 3 col 0 open-palm pose"
    );
    assert!(saw_distortion, "ReturnZone emits DistortionWave shockwave");
}

#[test]
fn anderbro_stabs_in_the_air_without_a_direction() {
    // `Nebro.PressHighFiveMelee` dashes only with a held direction.
    let mut app = bro_app(14);
    step_app(&mut app, PlayerInput::default());
    let jump = PlayerInput {
        jump_just_pressed: true,
        jump_button_just_pressed: true,
        jump_held: true,
        ..default()
    };
    run_for(&mut app, 0.15, jump);
    let x = player_state(&mut app).0.x;
    step_app(&mut app, press_melee());
    assert_eq!(buffs(&app).anderbro_airdash_dir, AirDashDir::None);
    assert!(buffs(&app).rambro_knife_active);
    assert!(buffs(&app).anderbro_airdash_available);
    run_for(&mut app, 0.1, PlayerInput::default());
    assert_eq!(player_state(&mut app).0.x, x);
}

#[test]
fn anderbro_4way_airdash_blasts_wall_and_down_slam_triggers_superhero_landing() {
    let mut grid = TerrainGrid {
        width: 12,
        height: 10,
        cells: vec![vec![0; 12]; 10],
        back: vec![vec![0; 12]; 10],
        ..default()
    };
    grid.cells[0].fill(1);
    grid.cells[1].fill(1);
    for row in &mut grid.cells[2..=6] {
        row[6] = 1; // dirt wall on col 6
    }
    let hp = TerrainHealth::from_grid(&grid);
    // Start Anderbro airborne at (x=48, y=56), facing right toward wall at col 6 (x=96).
    let mut app = app_with_grid(grid, Vec2::new(48.0, 56.0));
    app.insert_resource(ActiveBroDef(bro_defs::BROS[14]));
    let mut b = ActiveSpecialBuffs::default();
    b.clear_modes();
    app.insert_resource(b);
    app.insert_resource(hp);
    app.insert_resource(crate::terrain::TerrainDirty::default());
    app.insert_resource(CameraShake::default());
    app.add_message::<Sfx>();
    app.add_message::<VfxEvent>();
    app.add_systems(Update, update_special_buffs.after(update_player));
    let pe = app
        .world_mut()
        .query_filtered::<Entity, With<Player>>()
        .single(app.world())
        .unwrap();
    app.world_mut()
        .entity_mut(pe)
        .insert((PlayerMelee::default(), PlayerLife::default()));

    // 1) Mid-air Melee + Right -> Superman horizontal air-dash -> slams wall at col 6 -> MakeDashBlast!
    step_app(
        &mut app,
        PlayerInput {
            move_x: 1.0,
            melee_just_pressed: true,
            ..Default::default()
        },
    );
    assert_eq!(
        app.world()
            .resource::<ActiveSpecialBuffs>()
            .anderbro_airdash_dir,
        AirDashDir::Right
    );
    for _ in 0..20 {
        step_app(&mut app, PlayerInput::default());
    }
    assert_eq!(
        app.world().resource::<TerrainGrid>().raw(6, 3),
        0,
        "Right Air-Dash wall impact MakeDashBlast destroys dirt wall at col 6"
    );

    // 2) Land to reset `airdash_available`, jump, then Melee + Down -> meteor ground slam!
    for _ in 0..35 {
        step_app(&mut app, PlayerInput::default());
    }
    assert!(
        app.world()
            .resource::<ActiveSpecialBuffs>()
            .anderbro_airdash_available,
        "landing resets Matrix air-dash availability"
    );
    step_app(
        &mut app,
        PlayerInput {
            jump_just_pressed: true,
            jump_held: true,
            ..Default::default()
        },
    );
    for _ in 0..6 {
        step_app(
            &mut app,
            PlayerInput {
                jump_held: true,
                ..Default::default()
            },
        );
    }
    step_app(
        &mut app,
        PlayerInput {
            move_y: -1.0,
            melee_just_pressed: true,
            ..Default::default()
        },
    );
    assert_eq!(
        app.world()
            .resource::<ActiveSpecialBuffs>()
            .anderbro_airdash_dir,
        AirDashDir::Down
    );
    let mut saw_stamp = false;
    for _ in 0..20 {
        step_app(&mut app, PlayerInput::default());
        if app
            .world()
            .resource::<ActiveSpecialBuffs>()
            .anderbro_stamp_timer
            > 0.1
        {
            saw_stamp = true;
            break;
        }
    }
    assert!(
        saw_stamp,
        "Down Air-Dash landing triggers MakeDashBlast + 0.40 s superhero stamp pose"
    );
    assert!(
        app.world().get::<PlayerLife>(pe).unwrap().invuln >= 0.25,
        "Down Air-Dash landing grants 0.33 s downSlamInvulnerabilityTime"
    );
}

#[test]
fn macbrover_dynamite_arcs_duck_lobs_sticks_to_wall_and_unsticks_when_wall_breaks() {
    let mut app = flat_test_app();
    app.insert_resource(ActiveBroDef(bro_defs::BROS[5]));
    app.insert_resource(ActiveSpecialBuffs::default());
    app.add_message::<Explosion>();
    app.add_systems(Update, update_bullets.after(update_player));

    // 1) Standing throw: exact `McBrover.UseFire` arc (`vx = 100`, `vy = 100`, `life = 1.0`).
    for i in 0..4 {
        step_app(
            &mut app,
            PlayerInput {
                fire_held: true,
                fire_just_pressed: i == 0,
                ..Default::default()
            },
        );
    }
    let (standing_vel, standing_life) = {
        let mut q = app.world_mut().query::<(&Bullet, &SachelPackSticky)>();
        let (b, s) = q
            .iter(app.world())
            .next()
            .expect("standing dynamite spawned");
        assert!(s.sticky_to_units && !s.is_wall_stuck());
        (b.vel, b.life)
    };
    assert!(
        (standing_vel.x - 100.0).abs() < 1.0 && standing_vel.y > 75.0 && standing_vel.y <= 100.0,
        "standing SachelPack throws at ~(100, 100) then falls under 600 px/s^2 gravity, got {standing_vel:?}"
    );
    assert!((standing_life - 1.0).abs() < 0.05);

    // Clear projectile and reset fire cooldown for ducking short-lob check.
    let old: Vec<Entity> = app
        .world_mut()
        .query_filtered::<Entity, With<Bullet>>()
        .iter(app.world())
        .collect();
    for e in old {
        app.world_mut().despawn(e);
    }
    let pe = app
        .world_mut()
        .query_filtered::<Entity, With<Player>>()
        .single(app.world())
        .unwrap();
    app.world_mut().get_mut::<Player>(pe).unwrap().fire_counter = 0.0;
    app.world_mut().get_mut::<Player>(pe).unwrap().was_fire = false;

    // 2) Ducking short-lob (`down && grounded && ducking`): `(vx * 0.5, 70)`.
    step_app(
        &mut app,
        PlayerInput {
            move_y: -1.0,
            ..Default::default()
        },
    );
    for i in 0..4 {
        step_app(
            &mut app,
            PlayerInput {
                move_y: -1.0,
                fire_held: true,
                fire_just_pressed: i == 0,
                ..Default::default()
            },
        );
    }
    let duck_vel = app
        .world_mut()
        .query::<&Bullet>()
        .iter(app.world())
        .next()
        .expect("ducking dynamite spawned")
        .vel;
    assert!(
        (duck_vel.x - 50.0).abs() < 1.0 && duck_vel.y > 45.0 && duck_vel.y <= 70.0,
        "ducking SachelPack short-lobs at ~(50, 70), got {duck_vel:?}"
    );

    // 3) Point-blank wall stick (`CheckSpawnPoint`): place a solid wall 1 tile to the right.
    let old: Vec<Entity> = app
        .world_mut()
        .query_filtered::<Entity, With<Bullet>>()
        .iter(app.world())
        .collect();
    for e in old {
        app.world_mut().despawn(e);
    }
    {
        let mut p = app.world_mut().get_mut::<Player>(pe).unwrap();
        p.fire_counter = 0.0;
        p.was_fire = false;
        p.facing = 1.0;
        p.ducking = false;
    }
    {
        let mut tf = app.world_mut().get_mut::<Transform>(pe).unwrap();
        tf.translation.x = 4.0 * TILE;
        tf.translation.y = 8.0 + SPRITE_OFFSET_Y;
    }
    {
        let mut grid = app.world_mut().resource_mut::<TerrainGrid>();
        grid.cells[1][5] = 1;
        grid.cells[2][5] = 1;
    }
    for i in 0..4 {
        step_app(
            &mut app,
            PlayerInput {
                fire_held: true,
                fire_just_pressed: i == 0,
                ..Default::default()
            },
        );
    }
    let (stick_entity, stuck_y) = {
        let mut q = app
            .world_mut()
            .query::<(Entity, &Bullet, &SachelPackSticky, &Transform)>();
        let (e, b, s, tf) = q.iter(app.world()).next().expect("wall-stuck dynamite");
        assert!(
            s.stuck_right && !s.sticky_to_units && b.vel == Vec2::ZERO,
            "SachelPack sticks right onto adjacent wall ({s:?}, vel={:?})",
            b.vel
        );
        (e, tf.translation.y)
    };

    // 4) Destroying the wall tile unsticks the dynamite so gravity pulls it down.
    {
        let mut grid = app.world_mut().resource_mut::<TerrainGrid>();
        grid.cells[1][5] = 0;
        grid.cells[2][5] = 0;
    }
    for _ in 0..5 {
        step_app(&mut app, PlayerInput::default());
    }
    let s_after = *app
        .world()
        .get::<SachelPackSticky>(stick_entity)
        .expect("dynamite still ticking after wall removed");
    let y_after = app
        .world()
        .get::<Transform>(stick_entity)
        .unwrap()
        .translation
        .y;
    assert!(
        !s_after.is_wall_stuck() && y_after < stuck_y,
        "destroying wall unsticks SachelPack and lets it fall ({s_after:?}, y {stuck_y} -> {y_after})"
    );

    // 5) Fuse expiry detonates in 28 px / 25 dmg blast + spawns ground FirePatch.
    for _ in 0..70 {
        step_app(&mut app, PlayerInput::default());
    }
    assert_eq!(
        app.world_mut()
            .query::<&SachelPackSticky>()
            .iter(app.world())
            .count(),
        0,
        "dynamite detonated after 1.0 s fuse"
    );
    assert!(
        app.world_mut()
            .query::<&crate::doodads::FirePatch>()
            .iter(app.world())
            .count()
            >= 1,
        "SachelPack detonation sets ground alight with FirePatch"
    );
}

#[test]
fn macbrover_dynamite_sticks_to_mook_panics_follows_and_detonates() {
    let mut app = flat_test_app();
    app.insert_resource(ActiveBroDef(bro_defs::BROS[5]));
    app.insert_resource(ActiveSpecialBuffs::default());
    app.insert_resource(crate::DoodadSprites::default());
    app.insert_resource(crate::terrain::TerrainDirty::default());
    app.add_message::<Explosion>();
    app.add_message::<crate::vfx::VfxEvent>();
    app.add_systems(
        Update,
        (
            update_bullets.after(update_player),
            crate::doodads::update_mooks.after(update_bullets),
            crate::doodads::resolve_doodad_hits.after(crate::doodads::update_mooks),
            crate::doodads::apply_explosions.after(crate::doodads::resolve_doodad_hits),
        ),
    );

    let pe = app
        .world_mut()
        .query_filtered::<Entity, With<Player>>()
        .single(app.world())
        .unwrap();
    {
        let mut tf = app.world_mut().get_mut::<Transform>(pe).unwrap();
        tf.translation.x = 4.0 * TILE;
        tf.translation.y = 8.0 + SPRITE_OFFSET_Y;
    }

    // Spawn a living Mook ~28 px ahead of MacBrover.
    let gun_e = app
        .world_mut()
        .spawn((
            Sprite::default(),
            Transform::default(),
            crate::doodads::MookGun,
        ))
        .id();
    let mook_start_x = 4.0 * TILE + 26.0;
    let mook_e = app
        .world_mut()
        .spawn((
            crate::doodads::Mook {
                alive: true,
                vel: Vec2::ZERO,
                facing: -1.0,
                grounded: true,
                home_x: mook_start_x,
                patrol_dir: -1.0,
                frame: 0,
                frame_counter: 0.0,
                fire_timer: 1.0,
                fire_anim: 0.0,
                gun_frame: 0,
                gun: gun_e,
                stun: 0.0,
            },
            crate::doodads::MookExtra {
                hp: 1,
                was_grounded: true,
                fall_start_y: 8.0,
                ..Default::default()
            },
            Sprite::default(),
            Transform::from_xyz(mook_start_x, 8.0 + SPRITE_OFFSET_Y, 0.0),
        ))
        .id();

    for i in 0..4 {
        step_app(
            &mut app,
            PlayerInput {
                fire_held: true,
                fire_just_pressed: i == 0,
                ..Default::default()
            },
        );
    }

    let mut stuck_at_step = None;
    for step in 0..25 {
        step_app(&mut app, PlayerInput::default());
        if let Some(s) = app
            .world_mut()
            .query::<&SachelPackSticky>()
            .iter(app.world())
            .next()
            && s.stuck_unit == Some(mook_e)
        {
            stuck_at_step = Some(step);
            break;
        }
    }
    assert!(
        stuck_at_step.is_some(),
        "SachelPack sticks to living Mook in flight instead of instant-killing on contact"
    );
    assert!(
        app.world()
            .get::<crate::doodads::Mook>(mook_e)
            .unwrap()
            .alive,
        "Mook stays alive while lit dynamite is stuck to it"
    );
    assert!(
        app.world()
            .get::<crate::doodads::MookExtra>(mook_e)
            .unwrap()
            .panic
            > 0.5,
        "stuck SachelPack makes Mook panic (`SachelPack.StickToUnit`)"
    );

    // Let panicking Mook sprint for 22 ticks and confirm dynamite rides along.
    for _ in 0..22 {
        step_app(&mut app, PlayerInput::default());
    }
    let mook_pos = app
        .world()
        .get::<Transform>(mook_e)
        .unwrap()
        .translation
        .truncate();
    let dyn_pos = app
        .world_mut()
        .query_filtered::<&Transform, With<SachelPackSticky>>()
        .iter(app.world())
        .next()
        .expect("dynamite still riding on panicking Mook")
        .translation
        .truncate();
    assert!(
        (mook_pos.x - mook_start_x).abs() > 8.0,
        "panicking Mook sprints away with lit dynamite ({mook_start_x} -> {})",
        mook_pos.x
    );
    assert!(
        dyn_pos.distance(mook_pos) < 14.0,
        "stuck SachelPack tracks Mook position (mook={mook_pos:?}, dyn={dyn_pos:?})"
    );

    // Let fuse expire -> blast kills the Mook!
    for _ in 0..65 {
        step_app(&mut app, PlayerInput::default());
    }
    assert!(
        app.world().get::<crate::doodads::Mook>(mook_e).is_none(),
        "stuck SachelPack detonates on fuse expiry and kills the Mook"
    );
}

#[test]
fn macbrover_turkey_special_throws_instantly_lures_mooks_and_detonates_at_zero_ammo() {
    let mut app = flat_test_app();
    app.insert_resource(ActiveBroDef(bro_defs::BROS[5]));
    app.insert_resource(ActiveSpecialBuffs::default());
    app.insert_resource(crate::DoodadSprites::default());
    app.insert_resource(crate::flow::ScreenFlash::default());
    app.add_message::<Explosion>();
    app.add_message::<FlashStun>();
    app.add_message::<FreezePulse>();
    app.add_message::<crate::vfx::VfxEvent>();
    app.add_systems(
        Update,
        (
            update_special_retriggers.before(update_player),
            update_grenades.after(update_player),
            crate::doodads::update_mooks.after(update_grenades),
        ),
    );

    let pe = app
        .world_mut()
        .query_filtered::<Entity, With<Player>>()
        .single(app.world())
        .unwrap();
    app.world_mut().get_mut::<Player>(pe).unwrap().special_ammo = 1;
    {
        let mut tf = app.world_mut().get_mut::<Transform>(pe).unwrap();
        tf.translation.x = 3.0 * TILE;
        tf.translation.y = 8.0 + SPRITE_OFFSET_Y;
    }

    // 1) Instant `PressSpecial()`: turkey spawns on the VERY FIRST frame with `life ~ 6.0 s`.
    step_app(
        &mut app,
        PlayerInput {
            special_just_pressed: true,
            ..Default::default()
        },
    );
    assert_eq!(
        app.world().get::<Player>(pe).unwrap().special_ammo,
        0,
        "throwing turkey spends 1 special ammo (now 0)"
    );
    let (turkey_e, turkey_life) = {
        let mut q = app.world_mut().query::<(Entity, &Grenade, &TurkeyLure)>();
        let (e, g, _) = q
            .iter(app.world())
            .next()
            .expect("SachelPackTurkey spawns immediately on PressSpecial without windup");
        (e, g.life)
    };
    assert!(
        (turkey_life - 6.0).abs() < 0.1,
        "SachelPackTurkey uses serialized 6.0 s fuse, got {turkey_life}"
    );

    // 2) Spawn a Mook 120 px away (within 200x100 `Map.AttractMooks` range):
    // Mook enters `Attracted` state, walks straight toward the turkey, and fires 0 bullets.
    let gun_e = app
        .world_mut()
        .spawn((
            Sprite::default(),
            Transform::default(),
            crate::doodads::MookGun,
        ))
        .id();
    let mook_start_x = 12.0 * TILE;
    let mook_e = app
        .world_mut()
        .spawn((
            crate::doodads::Mook {
                alive: true,
                vel: Vec2::ZERO,
                facing: 1.0,
                grounded: true,
                home_x: mook_start_x,
                patrol_dir: 1.0,
                frame: 0,
                frame_counter: 0.0,
                fire_timer: 0.05,
                fire_anim: 0.0,
                gun_frame: 0,
                gun: gun_e,
                stun: 0.0,
            },
            crate::doodads::MookExtra {
                hp: 1,
                was_grounded: true,
                fall_start_y: 8.0,
                ..Default::default()
            },
            Sprite::default(),
            Transform::from_xyz(mook_start_x, 8.0 + SPRITE_OFFSET_Y, 0.0),
        ))
        .id();

    for _ in 0..45 {
        step_app(&mut app, PlayerInput::default());
    }
    let mook_x = app.world().get::<Transform>(mook_e).unwrap().translation.x;
    let turkey_x = app
        .world()
        .get::<Transform>(turkey_e)
        .unwrap()
        .translation
        .x;
    assert!(
        app.world()
            .get::<crate::doodads::MookExtra>(mook_e)
            .unwrap()
            .attracted,
        "Mook within 200x100 px is attracted to SachelPackTurkey"
    );
    assert!(
        (mook_x - turkey_x).abs() < (mook_start_x - turkey_x).abs() - 16.0,
        "attracted Mook walks toward the turkey ({mook_start_x} -> {mook_x}, turkey={turkey_x})"
    );
    assert_eq!(
        app.world_mut()
            .query::<&crate::doodads::EnemyBullet>()
            .iter(app.world())
            .count(),
        0,
        "attracted Mook forgets hero and does not shoot at the turkey"
    );

    // 3) 2nd Special press detonates the turkey IMMEDIATELY even when `special_ammo == 0`!
    step_app(
        &mut app,
        PlayerInput {
            special_just_pressed: true,
            ..Default::default()
        },
    );
    assert_eq!(
        app.world_mut()
            .query::<&TurkeyLure>()
            .iter(app.world())
            .count(),
        0,
        "2nd Special detonates SachelPackTurkey immediately even at 0 special ammo"
    );
    assert_eq!(app.world().get::<Player>(pe).unwrap().special_ammo, 0);
    assert!(
        app.world_mut()
            .query::<&crate::doodads::FirePatch>()
            .iter(app.world())
            .count()
            >= 3,
        "SachelPackTurkey massive blast ignites ground FirePatches"
    );
}

#[test]
fn broinblack_noisy_cricket_progressive_beam_recoil_and_ground_fire_burn() {
    let mut app = flat_test_app();
    app.insert_resource(ActiveBroDef(bro_defs::BROS[8]));
    app.insert_resource(ActiveSpecialBuffs::default());
    app.insert_resource(crate::terrain::TerrainDirty::default());
    app.add_message::<Explosion>();
    app.add_message::<NoisyExplosion>();
    app.add_message::<crate::vfx::VfxEvent>();
    app.add_systems(
        Update,
        (
            update_bullets.after(update_player),
            crate::doodads::apply_explosions.after(update_bullets),
        ),
    );

    let pe = app
        .world_mut()
        .query_filtered::<Entity, With<Player>>()
        .single(app.world())
        .unwrap();

    for i in 0..4 {
        step_app(
            &mut app,
            PlayerInput {
                fire_held: true,
                fire_just_pressed: i == 0,
                ..Default::default()
            },
        );
    }

    let p = app.world().get::<Player>(pe).unwrap();
    assert!(
        p.vel.x < -100.0 && p.vel.y > 100.0 && !p.grounded,
        "NoisyCricket launches BroInBlack backward and upward (vel={:?})",
        p.vel
    );
    assert_eq!(
        app.world_mut()
            .query::<&NoisyCricketState>()
            .iter(app.world())
            .count(),
        1,
        "NoisyCricket projectile attaches NoisyCricketState"
    );

    let mut beam_times: Vec<f32> = Vec::new();
    let mut spark_count = 0usize;
    let mut saw_noisy_vfx = false;
    for _ in 0..18 {
        step_app(&mut app, PlayerInput::default());
        for ev in app
            .world_mut()
            .resource_mut::<Messages<crate::vfx::VfxEvent>>()
            .drain()
        {
            match ev {
                crate::vfx::VfxEvent::NoisyBeamSegment { frame_time, .. } => {
                    beam_times.push(frame_time);
                }
                crate::vfx::VfxEvent::PlasmaTrail { .. } => {
                    spark_count += 1;
                }
                crate::vfx::VfxEvent::NoisyExplosion { .. } => {
                    saw_noisy_vfx = true;
                }
                _ => {}
            }
        }
    }

    assert!(
        beam_times.len() >= 5,
        "NoisyCricket lays down 16px beam segments ({beam_times:?})"
    );
    assert!(
        beam_times.last().unwrap() > beam_times.first().unwrap(),
        "NoisyCricket.RunBeam progressively increases puffLife along beam ({beam_times:?})"
    );
    assert!(
        spark_count >= 3,
        "NoisyCricket.RunCricketEffects emits blue trail sparks ({spark_count})"
    );
    assert!(
        saw_noisy_vfx,
        "NoisyCricket detonates with VfxEvent::NoisyExplosion"
    );
    assert!(
        app.world_mut()
            .query::<&crate::doodads::FirePatch>()
            .iter(app.world())
            .count()
            >= 1,
        "NoisyCricket.MakeEffects sets ground alight with FirePatch"
    );
}

#[test]
fn broinblack_neuraliser_beam_grows_strobes_stops_at_walls_and_blinds_9s() {
    let mut app = flat_test_app();
    app.insert_resource(ActiveBroDef(bro_defs::BROS[8]));
    app.insert_resource(ActiveSpecialBuffs::default());
    app.insert_resource(crate::flow::ScreenFlash::default());
    app.add_message::<Explosion>();
    app.add_message::<FlashStun>();
    app.add_message::<NeuraliserPulse>();
    app.add_message::<crate::vfx::VfxEvent>();
    app.add_systems(
        Update,
        (
            update_special_buffs.after(update_player),
            crate::doodads::apply_flash_stun.after(update_special_buffs),
        ),
    );

    // Place a solid wall at col = 8 (x = 128), one Mook in front (col = 6) and
    // one Mook behind the wall (col = 11).
    {
        let mut grid = app.world_mut().resource_mut::<TerrainGrid>();
        for row in &mut grid.cells[1..5] {
            row[8] = 1;
        }
    }
    let gun1 = app
        .world_mut()
        .spawn((
            Sprite::default(),
            Transform::default(),
            crate::doodads::MookGun,
        ))
        .id();
    let gun2 = app
        .world_mut()
        .spawn((
            Sprite::default(),
            Transform::default(),
            crate::doodads::MookGun,
        ))
        .id();
    let front_mook = app
        .world_mut()
        .spawn((
            crate::doodads::Mook {
                alive: true,
                vel: Vec2::ZERO,
                facing: -1.0,
                grounded: true,
                home_x: 6.0 * TILE,
                patrol_dir: -1.0,
                frame: 0,
                frame_counter: 0.0,
                fire_timer: 1.0,
                fire_anim: 0.0,
                gun_frame: 0,
                gun: gun1,
                stun: 0.0,
            },
            Sprite::default(),
            Transform::from_xyz(6.0 * TILE, 8.0 + SPRITE_OFFSET_Y, 0.0),
        ))
        .id();
    let behind_wall_mook = app
        .world_mut()
        .spawn((
            crate::doodads::Mook {
                alive: true,
                vel: Vec2::ZERO,
                facing: -1.0,
                grounded: true,
                home_x: 11.0 * TILE,
                patrol_dir: -1.0,
                frame: 0,
                frame_counter: 0.0,
                fire_timer: 1.0,
                fire_anim: 0.0,
                gun_frame: 0,
                gun: gun2,
                stun: 0.0,
            },
            Sprite::default(),
            Transform::from_xyz(11.0 * TILE, 8.0 + SPRITE_OFFSET_Y, 0.0),
        ))
        .id();

    step_app(
        &mut app,
        PlayerInput {
            special_just_pressed: true,
            ..Default::default()
        },
    );

    let mut saw_white = false;
    let mut saw_black = false;
    let mut saw_shrink = false;
    let mut max_grown_x = 0.0_f32;
    for _ in 0..40 {
        step_app(&mut app, PlayerInput::default());
        let mut q = app.world_mut().query::<(&NeuraliserBeam, &Sprite)>();
        if let Some((beam, sp)) = q.iter(app.world()).next() {
            max_grown_x = max_grown_x.max(beam.grown_to_x);
            if sp.color == Color::WHITE {
                saw_white = true;
            }
            if sp.color == Color::BLACK {
                saw_black = true;
            }
            if !beam.growing && sp.custom_size.is_some_and(|s| s.y < 15.5) {
                saw_shrink = true;
            }
        }
    }

    assert!(
        saw_white && saw_black,
        "NeuraliserBeam strobes pure white and black (white={saw_white}, black={saw_black})"
    );
    assert!(
        saw_shrink,
        "NeuraliserBeam shrinks vertically from 16px to 0 over flashTime = 0.11 s"
    );
    assert!(
        (7.0 * TILE..=8.0 * TILE + 1.0).contains(&max_grown_x),
        "NeuraliserBeam stops dead at the solid wall at col 8 (max_grown_x={max_grown_x})"
    );
    assert_eq!(
        app.world_mut()
            .query::<&NeuraliserBeam>()
            .iter(app.world())
            .count(),
        0,
        "NeuraliserBeam despawns cleanly after flashing phase"
    );
    assert!(
        app.world()
            .get::<crate::doodads::Mook>(front_mook)
            .unwrap()
            .stun
            >= 8.5,
        "Mook in front of wall is blinded for 9.0 s by Neuraliser"
    );
    assert_eq!(
        app.world()
            .get::<crate::doodads::Mook>(behind_wall_mook)
            .unwrap()
            .stun,
        0.0,
        "Mook behind solid wall is protected from Neuraliser beam"
    );
}

#[test]
fn brominator_metal_mode_blocks_respend_marches_forward_and_grants_post_grace() {
    let mut app = flat_test_app();
    app.insert_resource(ActiveBroDef(bro_defs::BROS[10]));
    app.insert_resource(ActiveSpecialBuffs::default());
    app.add_message::<Explosion>();
    app.add_systems(Update, update_special_buffs.after(update_player));

    let pe = app
        .world_mut()
        .query_filtered::<Entity, With<Player>>()
        .single(app.world())
        .unwrap();
    app.world_mut().get_mut::<Player>(pe).unwrap().special_ammo = 2;
    app.world_mut().entity_mut(pe).insert(PlayerLife::default());
    app.world_mut().spawn((
        GunVisual,
        Sprite::default(),
        Transform::default(),
        Visibility::Inherited,
    ));

    // 1) Activate T-800 Metal Mode (4-frame AnimateSpecial -> 5.5 s Metal Mode).
    step_app(
        &mut app,
        PlayerInput {
            special_just_pressed: true,
            ..Default::default()
        },
    );
    for _ in 0..16 {
        step_app(&mut app, PlayerInput::default());
    }
    assert_eq!(
        app.world().get::<Player>(pe).unwrap().special_ammo,
        1,
        "activating Metal Mode spends 1 special ammo"
    );
    assert!(
        app.world().resource::<ActiveSpecialBuffs>().metal_timer > 5.0,
        "Metal Mode lasts 5.5 s"
    );

    // 2) Pressing Special again while already in Metal Mode must NOT spend ammo!
    step_app(
        &mut app,
        PlayerInput {
            special_just_pressed: true,
            ..Default::default()
        },
    );
    for _ in 0..12 {
        step_app(&mut app, PlayerInput::default());
    }
    assert_eq!(
        app.world().get::<Player>(pe).unwrap().special_ammo,
        1,
        "Brominator.UseSpecial ignores re-activation while already in Metal Mode"
    );

    // 3) Metal Mode windup is 1/3 (`~0.117 s` -> 8 frames) and holding forward
    // marches T-800 forward even while blasting full-auto minigun!
    let mut saw_windup_col = false;
    let mut saw_fire_col = false;
    for i in 0..18 {
        step_app(
            &mut app,
            PlayerInput {
                move_x: 1.0,
                fire_held: true,
                fire_just_pressed: i == 0,
                ..Default::default()
            },
        );
        let gun_rect = app
            .world_mut()
            .query_filtered::<&Sprite, With<GunVisual>>()
            .single(app.world())
            .unwrap()
            .rect
            .unwrap();
        let col = (gun_rect.min.x / 32.0).round() as usize;
        let row = (gun_rect.min.y / 32.0).round() as usize;
        if row == 0 && (7..=8).contains(&col) {
            saw_windup_col = true;
        }
        if row == 0 && (3..=6).contains(&col) {
            saw_fire_col = true;
        }
    }
    assert!(
        saw_windup_col && saw_fire_col,
        "Brominator.RunGun uses row 0 cols 7..=8 windup and cols 3..=6 firing (windup={saw_windup_col}, fire={saw_fire_col})"
    );
    let bullets = app.world_mut().query::<&Bullet>().iter(app.world()).count();
    assert!(
        bullets >= 2,
        "Metal Mode 1/3 minigun spin-up fires bullets well before 0.35 s ({bullets})"
    );
    assert!(
        app.world().get::<Player>(pe).unwrap().vel.x > 30.0,
        "Metal Mode T-800 marches forward while firing full-auto (vel={:?})",
        app.world().get::<Player>(pe).unwrap().vel
    );

    // 4) When Metal Mode expires, Brominator gets explicit 0.5 s post-metal grace!
    app.world_mut()
        .resource_mut::<ActiveSpecialBuffs>()
        .metal_timer = 0.01;
    app.world_mut().get_mut::<PlayerLife>(pe).unwrap().invuln = 0.0;
    step_app(&mut app, PlayerInput::default());
    assert_eq!(
        app.world().resource::<ActiveSpecialBuffs>().metal_timer,
        0.0
    );
    assert!(
        app.world().get::<PlayerLife>(pe).unwrap().invuln >= 0.45,
        "Metal Mode expiry grants 0.5 s post-metal invulnerability grace"
    );
}

#[test]
fn brominator_custom_melee_uppercut_chains_and_air_meteor_smash_craters_floor() {
    let mut app = flat_test_app();
    app.insert_resource(ActiveBroDef(bro_defs::BROS[10]));
    app.insert_resource(ActiveSpecialBuffs::default());
    app.insert_resource(crate::terrain::TerrainDirty::default());
    app.add_message::<Explosion>();
    app.add_message::<crate::vfx::VfxEvent>();
    app.add_systems(
        Update,
        crate::doodads::apply_explosions.after(update_player),
    );

    let pe = app
        .world_mut()
        .query_filtered::<Entity, With<Player>>()
        .single(app.world())
        .unwrap();
    app.world_mut()
        .entity_mut(pe)
        .insert((PlayerMelee::default(), PlayerLife::default()));
    // Settle onto the floor before testing ground Uppercut.
    step_app(&mut app, PlayerInput::default());

    // 1) Ground Uppercut (`row 8` / `row 9`, `cols 24..=31`, `vy = 750`, combo chain!).
    step_app(
        &mut app,
        PlayerInput {
            melee_just_pressed: true,
            ..Default::default()
        },
    );
    let first_row = app
        .world()
        .resource::<ActiveSpecialBuffs>()
        .brominator_melee_row;
    assert!(
        matches!(first_row, 8 | 9),
        "ground uppercut uses row 8 or 9 (got {first_row})"
    );
    let mut saw_uppercut_hitbox = false;
    let mut saw_second_row = false;
    for step in 0..38 {
        step_app(
            &mut app,
            PlayerInput {
                melee_just_pressed: step == 10,
                ..Default::default()
            },
        );
        if app
            .world_mut()
            .query::<&Bullet>()
            .iter(app.world())
            .any(|b| b.def.class == "BrominatorUppercut" && b.vel.y >= 700.0 && b.def.damage == 4)
        {
            saw_uppercut_hitbox = true;
        }
        let b = app.world().resource::<ActiveSpecialBuffs>();
        if b.brominator_melee_active && b.brominator_melee_row != first_row {
            saw_second_row = true;
        }
    }
    assert!(
        saw_uppercut_hitbox,
        "PerformUpperCut spawns 4-damage +750 vy skyward uppercut hitbox"
    );
    assert!(
        saw_second_row,
        "tapping melee mid-uppercut chains follow-up punch into alternate row"
    );

    // 2) Wait for ground combo to finish, then jump and trigger Airborne Meteor Smash (`row 10`).
    for _ in 0..25 {
        step_app(&mut app, PlayerInput::default());
    }
    step_app(
        &mut app,
        PlayerInput {
            jump_just_pressed: true,
            jump_held: true,
            ..Default::default()
        },
    );
    for _ in 0..7 {
        step_app(
            &mut app,
            PlayerInput {
                jump_held: true,
                ..Default::default()
            },
        );
    }
    step_app(
        &mut app,
        PlayerInput {
            melee_just_pressed: true,
            ..Default::default()
        },
    );
    {
        let b = app.world().resource::<ActiveSpecialBuffs>();
        assert!(
            b.brominator_melee_active
                && b.brominator_melee_smashing
                && b.brominator_melee_row == 10,
            "airborne melee triggers row 10 T-800 Meteor Smash"
        );
    }
    let mut saw_smash_wave = false;
    let mut saw_distortion = false;
    for _ in 0..35 {
        step_app(&mut app, PlayerInput::default());
        if app
            .world_mut()
            .query::<&Bullet>()
            .iter(app.world())
            .any(|b| b.def.class == "BrominatorSmashWave" && b.def.damage == 10)
        {
            saw_smash_wave = true;
        }
        for ev in app
            .world_mut()
            .resource_mut::<Messages<crate::vfx::VfxEvent>>()
            .drain()
        {
            if matches!(ev, crate::vfx::VfxEvent::DistortionRing { .. }) {
                saw_distortion = true;
            }
        }
    }
    assert!(
        saw_smash_wave,
        "MakeSmashBlast spawns 64 px / 10 dmg enemy crush shockwave on landing"
    );
    assert!(
        saw_distortion,
        "MakeSmashBlast emits ground wave / distortion shockwave"
    );
    assert!(
        app.world().get::<PlayerLife>(pe).unwrap().invuln >= 0.01
            || app.world().resource::<crate::terrain::TerrainDirty>().0,
        "MakeSmashBlast carves floor crater and grants landing invulnerability"
    );
}

#[test]
fn brobocop_auto9_full_charge_fires_35_rounds_with_progressive_spread_and_delay() {
    let mut app = flat_test_app();
    app.insert_resource(ActiveBroDef(bro_defs::BROS[11]));
    app.insert_resource(ActiveSpecialBuffs::default());
    app.add_message::<Sfx>();

    // Hold fire for 2.75 s (165 ticks) to reach full charge (`2.65 s`).
    let mut saw_ready_sfx = false;
    for i in 0..165 {
        step_app(
            &mut app,
            PlayerInput {
                fire_held: true,
                fire_just_pressed: i == 0,
                ..Default::default()
            },
        );
        for s in app.world_mut().resource_mut::<Messages<Sfx>>().drain() {
            if s == Sfx::BrobocopChargeReady {
                saw_ready_sfx = true;
            }
        }
    }
    assert!(
        saw_ready_sfx
            && app
                .world()
                .resource::<ActiveSpecialBuffs>()
                .brobocop_charge_ready,
        "holding Auto-9 for 2.65 s triggers BrobocopChargeReady"
    );

    // Release fire -> exact `Brobocop.UseFire` formula queues 35 rounds at 4 per burst tick!
    step_app(&mut app, PlayerInput::default());
    {
        let b = app.world().resource::<ActiveSpecialBuffs>();
        assert_eq!(
            b.brobocop_burst_round, 4,
            "full charge fires 4 bullets per burst tick"
        );
        assert!(
            b.brobocop_burst_left >= 31,
            "full charge queues 35-round burst (remaining after tick 1: {})",
            b.brobocop_burst_left
        );
    }

    for _ in 0..25 {
        step_app(&mut app, PlayerInput::default());
    }
    let bullets: Vec<(i32, f32)> = app
        .world_mut()
        .query::<&Bullet>()
        .iter(app.world())
        .map(|b| (b.def.damage, b.def.life))
        .collect();
    assert_eq!(
        bullets.len(),
        35,
        "full Auto-9 charge unleashes exactly 35 bullets"
    );
    assert!(
        bullets
            .iter()
            .all(|&(dmg, life)| dmg == 3 && (life - 0.45).abs() < 0.01),
        "Bullet BroboCop uses serialized damage = 3, life = 0.45 s"
    );
    let b = app.world().resource::<ActiveSpecialBuffs>();
    assert!(
        b.brobocop_variation >= 2.0,
        "progressive bulletVariation ramps during burst (got {})",
        b.brobocop_variation
    );
    assert!(
        b.brobocop_fire_delay > 0.0,
        "post-burst 0.25 s fireDelay activates after burst finishes"
    );
}

#[test]
fn brobocop_targeting_freezes_hero_builds_4edge_frame_and_punch_lunges() {
    let mut app = flat_test_app();
    app.insert_resource(ActiveBroDef(bro_defs::BROS[11]));
    app.insert_resource(ActiveSpecialBuffs::default());
    app.add_message::<Explosion>();
    app.add_message::<VfxEvent>();
    app.add_message::<Sfx>();
    app.add_systems(
        Update,
        (
            update_special_retriggers.before(update_player),
            update_brobocop_targeting.after(update_player),
        ),
    );

    let pe = app
        .world_mut()
        .query_filtered::<Entity, With<Player>>()
        .single(app.world())
        .unwrap();
    app.world_mut()
        .entity_mut(pe)
        .insert(PlayerMelee::default());
    step_app(&mut app, PlayerInput::default());

    // 1) Activate targeting: freezes BroboCop's walking/jumping while arrows steer crosshair!
    step_app(
        &mut app,
        PlayerInput {
            special_just_pressed: true,
            ..Default::default()
        },
    );
    for _ in 0..15 {
        step_app(&mut app, PlayerInput::default());
    }
    assert!(
        app.world()
            .resource::<ActiveSpecialBuffs>()
            .brobocop_targeting_active,
        "RobrocopTargetingSystem locks hero movement while scanning"
    );
    let visual_count = app
        .world_mut()
        .query::<&BrobocopTargetVisual>()
        .iter(app.world())
        .count();
    assert!(
        visual_count >= 8,
        "targeting HUD spawns h_line, v_line, 4-edge viewport frame, reticle, and label (got {visual_count})"
    );
    let start_x = app.world().get::<Transform>(pe).unwrap().translation.x;
    for i in 0..10 {
        step_app(
            &mut app,
            PlayerInput {
                move_x: 1.0,
                move_y: 1.0,
                jump_just_pressed: i == 0,
                jump_held: true,
                ..Default::default()
            },
        );
    }
    let after_x = app.world().get::<Transform>(pe).unwrap().translation.x;
    assert!(
        (after_x - start_x).abs() < 1.0 && app.world().get::<Player>(pe).unwrap().grounded,
        "directional input & jump steer crosshair without moving BroboCop ({start_x} -> {after_x})"
    );

    // 2nd Special closes targeting cleanly.
    step_app(
        &mut app,
        PlayerInput {
            special_just_pressed: true,
            ..Default::default()
        },
    );
    for _ in 0..6 {
        step_app(&mut app, PlayerInput::default());
    }
    assert!(
        !app.world()
            .resource::<ActiveSpecialBuffs>()
            .brobocop_targeting_active
    );

    // 2) Custom Cyborg Punch melee (`meleeType = 11`): lunges at 1.7x speed + spawns 4-dmg punch!
    step_app(
        &mut app,
        PlayerInput {
            melee_just_pressed: true,
            ..Default::default()
        },
    );
    let mut saw_lunge = false;
    let mut saw_punch = false;
    for _ in 0..24 {
        step_app(&mut app, PlayerInput::default());
        if app.world().get::<Player>(pe).unwrap().vel.x.abs() > 150.0 {
            saw_lunge = true;
        }
        if app
            .world_mut()
            .query::<&Bullet>()
            .iter(app.world())
            .any(|b| b.def.class == "BrobocopPunch" && b.def.damage == 4)
        {
            saw_punch = true;
        }
    }
    assert!(
        saw_lunge,
        "BroboCop ground punch lunges forward at 1.7x speed on frames 2..=5"
    );
    assert!(
        saw_punch,
        "PerformBroboCopPunchAttack spawns 4-damage cyborg punch on frame 4"
    );
}

#[test]
fn broracus_flamethrower_dual_stream_and_flame_wave_grenade_bfs_flood() {
    let mut app = flat_test_app();
    app.insert_resource(ActiveBroDef(bro_defs::BROS[2]));
    app.insert_resource(ActiveSpecialBuffs::default());
    app.insert_resource(crate::flow::ScreenFlash::default());
    app.add_message::<Explosion>();
    app.add_message::<FlashStun>();
    app.add_message::<FreezePulse>();
    app.add_message::<VfxEvent>();
    app.add_message::<Sfx>();
    app.add_systems(Update, update_grenades.after(update_player));

    // Place a solid wall at col 14 to verify BFS flame wave never crosses solid walls.
    {
        let mut grid = app.world_mut().resource_mut::<TerrainGrid>();
        for row in &mut grid.cells[1..6] {
            row[14] = 1;
        }
    }

    // 1) Dual-stream flamethrower primary (`120` & `150 px/s + xI`, `life = 0.35/0.36`).
    for i in 0..4 {
        step_app(
            &mut app,
            PlayerInput {
                fire_held: true,
                fire_just_pressed: i == 0,
                ..Default::default()
            },
        );
    }
    let flames: Vec<(f32, f32)> = app
        .world_mut()
        .query::<&Bullet>()
        .iter(app.world())
        .filter(|b| b.def.class == "FlameBullet")
        .map(|b| (b.vel.x, b.def.life))
        .collect();
    assert!(
        flames.len() >= 2
            && flames.iter().any(|&(vx, _)| (vx - 120.0).abs() < 15.0)
            && flames.iter().any(|&(vx, _)| (vx - 150.0).abs() < 15.0),
        "BaBroracus fires dual 120 & 150 px/s FlameBullet streams ({flames:?})"
    );

    // 2) Special: `GrenadeFlameWave` detonates into BFS-flooding `FlameWaveCloud`!
    step_app(
        &mut app,
        PlayerInput {
            special_just_pressed: true,
            ..Default::default()
        },
    );
    let mut saw_grenade = false;
    let mut saw_wave = false;
    let mut max_ignited = 0usize;
    let mut puff_count = 0usize;
    for _ in 0..160 {
        step_app(&mut app, PlayerInput::default());
        if app
            .world_mut()
            .query::<&FlameWaveGrenade>()
            .iter(app.world())
            .count()
            > 0
        {
            saw_grenade = true;
        }
        for w in app.world_mut().query::<&FlameWaveCloud>().iter(app.world()) {
            saw_wave = true;
            max_ignited = max_ignited.max(w.cells_ignited);
        }
        for ev in app.world_mut().resource_mut::<Messages<VfxEvent>>().drain() {
            if matches!(ev, VfxEvent::FlamePuff { .. }) {
                puff_count += 1;
            }
        }
    }
    assert!(saw_grenade, "Broracus throws FlameWaveGrenade special");
    assert!(
        saw_wave && max_ignited >= 12,
        "GrenadeFlameWave spawns BFS FlameWaveCloud flooding open cells (max_ignited={max_ignited})"
    );
    assert!(
        puff_count >= 12,
        "FlameWaveCloud emits billowing FlamePuff sprites ({puff_count})"
    );
    assert!(
        app.world_mut()
            .query::<&crate::doodads::FirePatch>()
            .iter(app.world())
            .count()
            >= 2,
        "FlameWaveCloud lights ground FirePatches along floor cells"
    );
}

#[test]
fn broracus_mr_t_dash_punch_combos_and_smashes_5hp_brick_wall() {
    let mut app = flat_test_app();
    app.insert_resource(ActiveBroDef(bro_defs::BROS[2]));
    app.insert_resource(ActiveSpecialBuffs::default());
    app.insert_resource(crate::terrain::TerrainDirty::default());

    let pe = app
        .world_mut()
        .query_filtered::<Entity, With<Player>>()
        .single(app.world())
        .unwrap();
    app.world_mut()
        .entity_mut(pe)
        .insert(PlayerMelee::default());

    // Place a 5-HP stone/brick tile right beside B.A. Broracus at col 4, row 1.
    {
        let mut tf = app.world_mut().get_mut::<Transform>(pe).unwrap();
        tf.translation.x = 3.0 * TILE;
        tf.translation.y = 8.0 + SPRITE_OFFSET_Y;
    }
    {
        let mut grid = app.world_mut().resource_mut::<TerrainGrid>();
        grid.cells[1][4] = 1;
    }
    {
        let grid = app.world().resource::<TerrainGrid>().clone();
        let mut hp = crate::terrain::TerrainHealth::from_grid(&grid);
        hp.hp[1][4] = 5;
        app.insert_resource(hp);
    }

    step_app(&mut app, PlayerInput::default());
    step_app(
        &mut app,
        PlayerInput {
            melee_just_pressed: true,
            ..Default::default()
        },
    );

    let mut saw_dash = false;
    let mut saw_punch = false;
    for _ in 0..24 {
        step_app(&mut app, PlayerInput::default());
        if app.world().get::<Player>(pe).unwrap().vel.x > 80.0 {
            saw_dash = true;
        }
        if app
            .world_mut()
            .query::<&Bullet>()
            .iter(app.world())
            .any(|b| b.def.class == "BroracusPunch" && b.def.damage == 6 && b.vel.y >= 200.0)
        {
            saw_punch = true;
        }
    }
    assert!(
        saw_dash,
        "B.A. Broracus custom melee dashes forward at full run speed"
    );
    assert!(
        saw_punch,
        "PerformPunchAttack spawns 6-damage (250, 250) Mr. T punch hitbox"
    );
    assert_eq!(
        app.world().resource::<TerrainGrid>().cells[1][4],
        0,
        "BaBroracus.TryMeleeTerrain shatters a 5-HP wall in a single punch!"
    );
}

#[test]
fn rambro_m60_fires_exact_spread_and_ejects_right_angle_brass_shells() {
    let mut app = flat_test_app();
    app.insert_resource(ActiveBroDef(*bro_defs::by_id(0).unwrap()));
    app.insert_resource(ActiveSpecialBuffs::default());
    app.add_message::<VfxEvent>();
    app.add_message::<Sfx>();
    let pe = app
        .world_mut()
        .query_filtered::<Entity, With<Player>>()
        .single(app.world())
        .unwrap();
    {
        let mut tf = app.world_mut().get_mut::<Transform>(pe).unwrap();
        tf.translation.x = 64.0;
        tf.translation.y = 8.0 + SPRITE_OFFSET_Y;
    }

    // Settle on ground, then hold Fire for 0.35 s (3+ M60 rounds @ 0.10 s).
    step_app(&mut app, PlayerInput::default());
    let mut shells: Vec<Vec2> = Vec::new();
    let mut muzzle_flashes = 0usize;
    for i in 0..18 {
        step_app(
            &mut app,
            PlayerInput {
                fire_held: true,
                fire_just_pressed: i == 0,
                ..Default::default()
            },
        );
        let mut mr = app.world_mut().resource_mut::<Messages<VfxEvent>>();
        for ev in mr.drain() {
            match ev {
                VfxEvent::RambroShellCasing { pos, .. } => shells.push(pos),
                VfxEvent::MuzzleFlash { .. } => muzzle_flashes += 1,
                _ => {}
            }
        }
    }
    let bullets: Vec<(Vec2, i32)> = app
        .world_mut()
        .query::<&Bullet>()
        .iter(app.world())
        .filter(|b| b.def.class == "BulletRambro")
        .map(|b| (b.vel, b.def.damage))
        .collect();
    assert!(
        bullets.len() >= 3,
        "M60 fires at 0.10 s cadence (got {})",
        bullets.len()
    );
    for (vel, dmg) in &bullets {
        assert_eq!(*dmg, 1, "BulletRambro base damage is 1");
        assert!(
            (vel.x - 400.0).abs() < 0.01 && vel.y.abs() <= 20.001,
            "M60 velocity matches exact (400, Random.Range(-20, 20)): {vel:?}"
        );
    }
    assert_eq!(
        shells.len(),
        bullets.len(),
        "every Rambro M60 shot ejects one MachineGunShell brass casing"
    );
    assert_eq!(muzzle_flashes, bullets.len());
    for pos in &shells {
        assert!(
            (pos.x - (64.0 - 5.0)).abs() < 0.5 && (pos.y - (8.0 + 11.0)).abs() < 0.5,
            "shell spawns over Rambro's shoulder at (X - 5*dir, Y + 11), got {pos:?}"
        );
    }
}

#[test]
fn rambro_frag_grenade_has_500_gravity_enemy_bonk_warning_pulse_and_throwback() {
    let mut app = flat_test_app();
    app.insert_resource(ActiveBroDef(*bro_defs::by_id(0).unwrap()));
    app.insert_resource(ActiveSpecialBuffs::default());
    app.insert_resource(crate::flow::ScreenFlash::default());
    app.add_message::<Explosion>();
    app.add_message::<FlashStun>();
    app.add_message::<FreezePulse>();
    app.add_message::<Sfx>();
    app.add_message::<VfxEvent>();
    app.add_systems(
        Update,
        (
            update_special_retriggers.before(update_player),
            update_grenades.after(update_player),
        ),
    );
    let pe = app
        .world_mut()
        .query_filtered::<Entity, With<Player>>()
        .single(app.world())
        .unwrap();
    {
        let mut tf = app.world_mut().get_mut::<Transform>(pe).unwrap();
        tf.translation.x = 64.0;
        tf.translation.y = 8.0 + SPRITE_OFFSET_Y;
    }

    // 1) Throw Rambro's frag grenade standing: verify 2.0 s fuse and 500 px/s² arc.
    step_app(&mut app, PlayerInput::default());
    step_app(
        &mut app,
        PlayerInput {
            special_just_pressed: true,
            ..Default::default()
        },
    );
    for _ in 0..12 {
        step_app(&mut app, PlayerInput::default());
    }
    let (ge, init_life, init_vel) = {
        let mut q = app
            .world_mut()
            .query::<(Entity, &Grenade, &RambroFragGrenade)>();
        let (e, g, _) = q
            .single(app.world())
            .expect("Rambro throws authentic RambroFragGrenade");
        (e, g.life, g.vel)
    };
    assert!(
        init_life > 1.85 && init_life <= 2.0,
        "Grenade.prefab lifeM = 0.8 gives 2.0 s fuse (got {init_life})"
    );
    assert!(init_vel.x > 190.0 && init_vel.y > 100.0);

    // Step 0.65 s so the 500 px/s² arc lands far past 100 px (whereas 1100 px/s² fell at ~54 px).
    for _ in 0..38 {
        step_app(&mut app, PlayerInput::default());
    }
    let landed_x = app.world().get::<Transform>(ge).unwrap().translation.x;
    assert!(
        landed_x > 165.0,
        "500 px/s² Shrapnel gravity carries grenade >100 px forward (x={landed_x})"
    );

    // 2) Place a living Mook right underneath a falling grenade to verify BounceOffEnemies,
    //    then let fuse drop below 0.5 s to verify RedWarningPulse + Mook panic + detonation.
    let mook_gun = app.world_mut().spawn_empty().id();
    let mook_ent = app
        .world_mut()
        .spawn((
            crate::doodads::Mook {
                vel: Vec2::ZERO,
                facing: -1.0,
                grounded: true,
                frame: 0,
                frame_counter: 0.0,
                gun_frame: 0,
                fire_timer: 1.0,
                fire_anim: 0.0,
                alive: true,
                home_x: 180.0,
                patrol_dir: -1.0,
                gun: mook_gun,
                stun: 0.0,
            },
            crate::doodads::MookExtra {
                hp: 5,
                ..Default::default()
            },
            Transform::from_xyz(180.0, 8.0 + 15.0, 0.0),
        ))
        .id();

    {
        let mut g = app.world_mut().get_mut::<Grenade>(ge).unwrap();
        g.vel = Vec2::new(60.0, -160.0);
        g.life = 0.85;
        let mut tf = app.world_mut().get_mut::<Transform>(ge).unwrap();
        tf.translation.x = 180.0;
        tf.translation.y = 20.0;
    }
    let mut saw_warning_pulse = false;
    let mut saw_mook_bonk = false;
    let mut saw_mook_panic = false;
    let mut saw_blast = false;
    for _ in 0..65 {
        step_app(&mut app, PlayerInput::default());
        if let Some(g) = app.world().get::<Grenade>(ge)
            && g.vel.y > 90.0
        {
            saw_mook_bonk = true;
        }
        if app
            .world()
            .get::<crate::doodads::MookExtra>(mook_ent)
            .is_some_and(|ex| ex.panic > 0.1)
        {
            saw_mook_panic = true;
        }
        let mut vr = app.world_mut().resource_mut::<Messages<VfxEvent>>();
        for ev in vr.drain() {
            if matches!(ev, VfxEvent::RedWarningPulse { .. }) {
                saw_warning_pulse = true;
            }
        }
        let mut br = app.world_mut().resource_mut::<Messages<Explosion>>();
        for ev in br.drain() {
            if ev.radius == 48.0 && ev.damage == 25 {
                saw_blast = true;
            }
        }
    }
    assert!(
        saw_mook_bonk,
        "falling grenade bonks Mook and bounces up (+140 vy)"
    );
    assert!(
        saw_warning_pulse,
        "RunWarnings emits puff_WarningRed Bigger pulse"
    );
    assert!(
        saw_mook_panic,
        "life < 0.5 s panics nearby Mooks within 28 px"
    );
    assert!(saw_blast, "grenade detonates in 48 px / 25 dmg blast");

    // 3) ThrowBackGrenade: spawn a low-fuse grenade within 20 px of Rambro and press Melee.
    let tb_ent = app
        .world_mut()
        .spawn((
            Grenade {
                vel: Vec2::new(-10.0, 0.0),
                life: 0.25,
                spin: 0.0,
                def: bro_defs::by_id(0).unwrap().special,
                stuck: false,
            },
            RambroFragGrenade::default(),
            Sprite::default(),
            Transform::from_xyz(72.0, 14.0, Z_BULLET - 0.2),
        ))
        .id();
    step_app(
        &mut app,
        PlayerInput {
            melee_just_pressed: true,
            ..Default::default()
        },
    );
    let tb_g = app.world().get::<Grenade>(tb_ent).unwrap();
    assert!(
        tb_g.vel.x >= 180.0 && tb_g.life >= 0.65,
        "melee near live grenade kicks it forward with >=0.7s min life (vel={:?}, life={})",
        tb_g.vel,
        tb_g.life
    );
}

#[test]
fn rambro_three_stance_knife_melee_combo_dash_and_fire_cancel() {
    let mut app = flat_test_app();
    app.insert_resource(ActiveBroDef(*bro_defs::by_id(0).unwrap()));
    app.insert_resource(ActiveSpecialBuffs::default());
    app.add_message::<Sfx>();
    app.add_message::<VfxEvent>();

    let pe = app
        .world_mut()
        .query_filtered::<Entity, With<Player>>()
        .single(app.world())
        .unwrap();
    app.world_mut()
        .entity_mut(pe)
        .insert(PlayerMelee::default());
    {
        let mut tf = app.world_mut().get_mut::<Transform>(pe).unwrap();
        tf.translation.x = 3.0 * TILE;
        tf.translation.y = 8.0 + SPRITE_OFFSET_Y;
    }

    // Place a 4-HP dirt block at col 4, row 1 right in front of Rambro.
    {
        let mut grid = app.world_mut().resource_mut::<TerrainGrid>();
        grid.cells[1][4] = 1;
        let hp = crate::terrain::TerrainHealth::from_grid(&grid);
        app.insert_resource(hp);
    }

    // 1) Standing knife: row 0 cols 25..=31 + 2-damage terrain hit + combo follow-up.
    step_app(&mut app, PlayerInput::default());
    step_app(
        &mut app,
        PlayerInput {
            melee_just_pressed: true,
            ..Default::default()
        },
    );
    let stand_rect = app.world().get::<Sprite>(pe).unwrap().rect.unwrap();
    assert_eq!(stand_rect.min.y, 0.0, "standing knife uses row 0");
    assert!(
        stand_rect.min.x >= 25.0 * 32.0,
        "standing knife uses cols 25..=31 (got x={})",
        stand_rect.min.x
    );
    // Queue follow-up on frame <= 3 and let both slashes strike the 4-HP dirt block (2 + 2 = broken!).
    for i in 0..42 {
        step_app(
            &mut app,
            PlayerInput {
                melee_just_pressed: i == 5,
                ..Default::default()
            },
        );
    }
    assert_eq!(
        app.world().resource::<TerrainGrid>().cells[1][4],
        0,
        "two chained 2-dmg BroBase.TryMeleeTerrain knife slashes break a 4-HP dirt block"
    );

    // 2) Dashing knife (grounded + move_x): row 5 cols 17..=23 + forward lunge + Fire cancels melee!
    for _ in 0..6 {
        step_app(&mut app, PlayerInput::default());
    }
    step_app(
        &mut app,
        PlayerInput {
            move_x: 1.0,
            melee_just_pressed: true,
            ..Default::default()
        },
    );
    let dash_rect = app.world().get::<Sprite>(pe).unwrap().rect.unwrap();
    assert_eq!(
        dash_rect.min.y,
        5.0 * 32.0,
        "dashing knife uses row 5 (cols 17..=23)"
    );
    assert!(dash_rect.min.x >= 17.0 * 32.0 && dash_rect.min.x <= 23.0 * 32.0);
    // Advance into frame 2..3 lunge, then cancel immediately with Fire!
    let mut saw_lunge = false;
    for _ in 0..12 {
        step_app(&mut app, PlayerInput::default());
        if app.world().get::<Player>(pe).unwrap().vel.x >= 100.0 {
            saw_lunge = true;
        }
    }
    assert!(saw_lunge, "dashing knife lunges forward at full run speed");
    for i in 0..3 {
        step_app(
            &mut app,
            PlayerInput {
                fire_held: true,
                fire_just_pressed: i == 0,
                ..Default::default()
            },
        );
    }
    assert!(
        !app.world()
            .resource::<ActiveSpecialBuffs>()
            .rambro_knife_active,
        "TestVanDammeAnim.UseFire cancels active knife melee immediately"
    );
    assert!(
        app.world_mut()
            .query::<&Bullet>()
            .iter(app.world())
            .any(|b| b.def.class == "BulletRambro"),
        "canceling knife with Fire immediately fires M60"
    );
}

#[test]
fn brommando_rpg_fires_constant_150_speed_070_cadence_and_explodes_on_expiry() {
    let mut app = flat_test_app();
    app.insert_resource(ActiveBroDef(*bro_defs::by_id(1).unwrap()));
    app.insert_resource(ActiveSpecialBuffs::default());
    app.add_message::<Explosion>();
    app.add_message::<Sfx>();
    app.add_message::<VfxEvent>();
    app.add_systems(Update, update_bullets.after(update_player));

    let pe = app
        .world_mut()
        .query_filtered::<Entity, With<Player>>()
        .single(app.world())
        .unwrap();
    {
        let mut tf = app.world_mut().get_mut::<Transform>(pe).unwrap();
        tf.translation.x = 48.0;
        tf.translation.y = 8.0 + SPRITE_OFFSET_Y;
    }

    // Settle, then fire first RPG.
    step_app(&mut app, PlayerInput::default());
    for i in 0..3 {
        step_app(
            &mut app,
            PlayerInput {
                fire_held: true,
                fire_just_pressed: i == 0,
                ..Default::default()
            },
        );
    }
    let (re, spawn_pos, spawn_vel) = {
        let mut q = app
            .world_mut()
            .query::<(Entity, &Bullet, &Transform, &BrommandoRocket)>();
        let (e, b, tf, _) = q
            .single(app.world())
            .expect("Brommando spawns BrommandoRocket");
        (e, tf.translation.truncate(), b.vel)
    };
    assert!(
        (spawn_pos.x - (48.0 + 12.0)).abs() < 4.0 && (spawn_pos.y - (8.0 + 9.0)).abs() < 1.0,
        "RPG spawns at exact (X + 12*dir, Y + 9), got {spawn_pos:?}"
    );
    assert!(
        (spawn_vel.x - 150.0).abs() < 0.01 && spawn_vel.y == 0.0,
        "RPG launches at constant 150 px/s, got {spawn_vel:?}"
    );

    // Step 0.30 s while NOT holding fire: speed MUST remain 150 px/s (no booster acceleration),
    // and RocketSmoke emits every 0.0334 s!
    let mut smoke_puffs = 0usize;
    for _ in 0..18 {
        step_app(&mut app, PlayerInput::default());
        let mut vr = app.world_mut().resource_mut::<Messages<VfxEvent>>();
        for ev in vr.drain() {
            if matches!(ev, VfxEvent::RocketSmoke { .. }) {
                smoke_puffs += 1;
            }
        }
    }
    let mid_vel = app.world().get::<Bullet>(re).unwrap().vel;
    assert!(
        (mid_vel.x - 150.0).abs() < 0.01,
        "Rocket.cs stays constant 150 px/s in flight (got {mid_vel:?})"
    );
    assert!(
        smoke_puffs >= 6,
        "Rocket.RunSmokeTrail emits smoke every 0.0334 s (got {smoke_puffs})"
    );

    // Step past life = 0.62 s: rocket detonates midair with 32 px / 10 dmg Explosion.
    let mut saw_boom = false;
    for _ in 0..25 {
        step_app(&mut app, PlayerInput::default());
        let mut br = app.world_mut().resource_mut::<Messages<Explosion>>();
        for ev in br.drain() {
            if (ev.radius - 32.0).abs() < 0.01 && ev.damage == 10 {
                saw_boom = true;
            }
        }
    }
    assert!(
        saw_boom,
        "Brommando RPG detonates in 32 px / 10 dmg blast on lifetime expiry"
    );

    // Hold Fire continuously for 1.50 s: at 0.70 s cadence (`fireDelay 0.60 + fireRate 0.10`),
    // at least 3 shots fire (whereas 0.85 s only fired 2).
    let mut shots = 0usize;
    for i in 0..92 {
        step_app(
            &mut app,
            PlayerInput {
                fire_held: true,
                fire_just_pressed: i == 0,
                ..Default::default()
            },
        );
        let mut vr = app.world_mut().resource_mut::<Messages<VfxEvent>>();
        for ev in vr.drain() {
            if matches!(ev, VfxEvent::MuzzleFlash { .. }) {
                shots += 1;
            }
        }
    }
    assert!(
        shots >= 3,
        "0.70 s RPG cadence fires >=3 rounds in 1.5 s (got {shots})"
    );
}

#[test]
fn brommando_special_fires_5_anchored_drunk_rockets_with_exact_accelerating_weave() {
    let mut app = flat_test_app();
    app.insert_resource(ActiveBroDef(*bro_defs::by_id(1).unwrap()));
    app.insert_resource(ActiveSpecialBuffs::default());
    app.add_message::<Explosion>();
    app.add_message::<Sfx>();
    app.add_message::<VfxEvent>();
    app.add_systems(
        Update,
        (
            update_special_buffs.after(update_player),
            update_bullets.after(update_special_buffs),
        ),
    );

    let pe = app
        .world_mut()
        .query_filtered::<Entity, With<Player>>()
        .single(app.world())
        .unwrap();
    {
        let mut tf = app.world_mut().get_mut::<Transform>(pe).unwrap();
        tf.translation.x = 48.0;
        tf.translation.y = 8.0 + SPRITE_OFFSET_Y;
    }

    // Trigger Special at x = 48.0, then after rocket #1 spawns on frame 4, run LEFT
    // so Brommando moves far away from the anchored `(specialX, specialY)`!
    step_app(&mut app, PlayerInput::default());
    step_app(
        &mut app,
        PlayerInput {
            special_just_pressed: true,
            ..Default::default()
        },
    );

    let mut spawn_positions: Vec<Vec2> = Vec::new();
    let mut seen: std::collections::HashSet<Entity> = std::collections::HashSet::new();
    let mut saw_accel = false;
    let mut saw_weave_and_pitch = false;

    for i in 0..55 {
        // After special animation finishes (~16 frames), run left to verify anchor independence!
        let move_x = if i >= 16 { -1.0 } else { 0.0 };
        step_app(
            &mut app,
            PlayerInput {
                move_x,
                ..Default::default()
            },
        );
        let mut q = app
            .world_mut()
            .query::<(Entity, &Bullet, &DrunkRocketState, &Transform)>();
        for (e, b, dr, tf) in q.iter(app.world()) {
            if seen.insert(e) {
                spawn_positions.push(tf.translation.truncate());
            }
            if dr.speed > 195.0 {
                saw_accel = true;
            }
            if b.vel.y.abs() > 15.0 && tf.rotation.to_euler(EulerRot::XYZ).2.abs() > 0.05 {
                saw_weave_and_pitch = true;
            }
        }
    }

    assert_eq!(
        spawn_positions.len(),
        5,
        "Brommando.UseSpecial + Update fires 5 total DrunkRockets (1 + 4 staggered), got {}",
        spawn_positions.len()
    );
    let anchor = Vec2::new(48.0 + 16.0, 8.0 + 6.5);
    for (idx, p) in spawn_positions.iter().enumerate() {
        assert!(
            (p.x - anchor.x).abs() < 6.0 && (p.y - anchor.y).abs() < 2.0,
            "DrunkRocket #{idx} must launch from anchored (specialX, specialY)={anchor:?}, got {p:?}"
        );
    }
    assert!(
        saw_accel,
        "DrunkRocket accelerates at +100 px/s² from 150 px/s"
    );
    assert!(
        saw_weave_and_pitch,
        "DrunkRocket weaves vertically and pitches its sprite along velocity"
    );
}

#[test]
fn brodell_shotgun_fires_exact_5_pellet_asymmetric_cone_and_ejects_shell() {
    let mut app = flat_test_app();
    app.insert_resource(ActiveBroDef(*bro_defs::by_id(3).unwrap()));
    app.insert_resource(ActiveSpecialBuffs::default());
    app.add_message::<Sfx>();
    app.add_message::<VfxEvent>();

    let pe = app
        .world_mut()
        .query_filtered::<Entity, With<Player>>()
        .single(app.world())
        .unwrap();
    {
        let mut tf = app.world_mut().get_mut::<Transform>(pe).unwrap();
        tf.translation.x = 64.0;
        tf.translation.y = 8.0 + SPRITE_OFFSET_Y;
    }

    step_app(&mut app, PlayerInput::default());
    let mut shells: Vec<Vec2> = Vec::new();
    for i in 0..3 {
        step_app(
            &mut app,
            PlayerInput {
                fire_held: true,
                fire_just_pressed: i == 0,
                ..Default::default()
            },
        );
        let mut vr = app.world_mut().resource_mut::<Messages<VfxEvent>>();
        for ev in vr.drain() {
            if let VfxEvent::RambroShellCasing { pos, .. } = ev {
                shells.push(pos);
            }
        }
    }

    let pellets: Vec<(Vec2, i32, f32)> = app
        .world_mut()
        .query::<&Bullet>()
        .iter(app.world())
        .map(|b| (b.vel, b.def.damage, b.def.life))
        .collect();
    assert_eq!(
        pellets.len(),
        5,
        "BrodellWalker.FireWeapon fires exact 5-pellet shotgun blast"
    );
    assert!(
        (pellets[0].0.x - 249.0).abs() < 0.1 && pellets[0].0.y >= 40.0 && pellets[0].0.y <= 75.0,
        "pellet 1 matches (0.83*300, +40..+75): {:?}",
        pellets[0].0
    );
    assert!(
        (pellets[1].0.x - 270.0).abs() < 0.1 && pellets[1].0.y >= 2.0 && pellets[1].0.y <= 17.0,
        "pellet 2 matches (0.90*300, +2..+17): {:?}",
        pellets[1].0
    );
    assert!(
        (pellets[2].0.x - 270.0).abs() < 0.1 && pellets[2].0.y <= -2.0 && pellets[2].0.y >= -17.0,
        "pellet 3 matches (0.90*300, -17..-2): {:?}",
        pellets[2].0
    );
    assert!(
        (pellets[3].0.x - 255.0).abs() < 0.1 && pellets[3].0.y <= -40.0 && pellets[3].0.y >= -75.0,
        "pellet 4 matches (0.85*300, -75..-40): {:?}",
        pellets[3].0
    );
    assert!(
        (pellets[4].0.x - 255.0).abs() < 0.1 && pellets[4].0.y >= -50.0 && pellets[4].0.y <= 30.0,
        "pellet 5 matches (0.85*300, -50..+30): {:?}",
        pellets[4].0
    );
    for (_, dmg, life) in &pellets {
        assert_eq!(*dmg, 3);
        assert!((*life - 0.30).abs() < 0.01);
    }
    assert_eq!(shells.len(), 1, "shotgun ejects 1 shell per blast");
    assert!(
        (shells[0].x - (64.0 + 9.0)).abs() < 0.5 && (shells[0].y - (8.0 + 14.0)).abs() < 0.5,
        "shotgun shell spawns at (X + 9*dir, Y + 14), got {:?}",
        shells[0]
    );
}

#[test]
fn brodell_airstrike_beacon_summons_5_diagonal_red_white_blue_missiles_and_burns_ground() {
    let mut app = flat_test_app();
    app.insert_resource(ActiveBroDef(*bro_defs::by_id(3).unwrap()));
    app.insert_resource(ActiveSpecialBuffs::default());
    app.insert_resource(crate::flow::ScreenFlash::default());
    app.add_message::<Explosion>();
    app.add_message::<FlashStun>();
    app.add_message::<FreezePulse>();
    app.add_message::<Sfx>();
    app.add_message::<VfxEvent>();
    app.add_systems(
        Update,
        (
            update_grenades.after(update_player),
            update_bullets.after(update_grenades),
        ),
    );

    let pe = app
        .world_mut()
        .query_filtered::<Entity, With<Player>>()
        .single(app.world())
        .unwrap();
    {
        let mut tf = app.world_mut().get_mut::<Transform>(pe).unwrap();
        tf.translation.x = 64.0;
        tf.translation.y = 8.0 + SPRITE_OFFSET_Y;
    }

    // Throw GrenadeAirstrike beacon.
    step_app(&mut app, PlayerInput::default());
    step_app(
        &mut app,
        PlayerInput {
            special_just_pressed: true,
            ..Default::default()
        },
    );
    for _ in 0..12 {
        step_app(&mut app, PlayerInput::default());
    }
    let beacon_ent = app
        .world_mut()
        .query_filtered::<Entity, With<AirstrikeBeacon>>()
        .single(app.world())
        .expect("Brodell throws AirstrikeBeacon");

    // Fast-forward beacon fuse to trigger GrenadeAirstrike.Death():
    // beacon must NOT explode terrain itself, and must summon 5 diagonal
    // Red/White/Blue BombardmentRockets + 5 AirstrikeLaserBeams!
    app.world_mut().get_mut::<Grenade>(beacon_ent).unwrap().life = 0.01;
    step_app(&mut app, PlayerInput::default());

    let beacon_booms = app
        .world_mut()
        .resource_mut::<Messages<Explosion>>()
        .drain()
        .count();
    assert_eq!(
        beacon_booms, 0,
        "GrenadeAirstrike beacon itself does not explode terrain"
    );

    let rockets: Vec<(Vec2, u8)> = app
        .world_mut()
        .query::<(&Bullet, &BombardmentRocket)>()
        .iter(app.world())
        .map(|(b, r)| (b.vel, r.color_slot))
        .collect();
    assert_eq!(
        rockets.len(),
        5,
        "GrenadeAirstrike summons 5 diagonal RocketBombardment missiles"
    );
    let slots: Vec<u8> = rockets.iter().map(|(_, s)| *s).collect();
    assert_eq!(
        slots,
        vec![0, 1, 2, 0, 1],
        "RedWhiteAndBlue cycles Red -> White -> Blue -> Red -> White"
    );
    for (vel, _) in &rockets {
        assert!(
            vel.x >= 200.0 && vel.x <= 230.0 && (vel.x + vel.y).abs() < 0.01,
            "airstrike missile dives at 45° (+num, -num) with num in 200..230, got {vel:?}"
        );
    }
    assert_eq!(
        app.world_mut()
            .query::<&AirstrikeLaserBeam>()
            .iter(app.world())
            .count(),
        5,
        "each missile projects a Red/White/Blue targeting laser beam"
    );

    // Step ~3.5 s so the diagonal missiles descend from offscreen upper-left,
    // impact the floor (without being prematurely culled!), explode (`28 px` / `10 dmg`),
    // and ignite `FirePatch` ground flames (`BurnGround_Local`)!
    let mut impacts = 0usize;
    for _ in 0..220 {
        step_app(&mut app, PlayerInput::default());
        let mut br = app.world_mut().resource_mut::<Messages<Explosion>>();
        for ev in br.drain() {
            if (ev.radius - 28.0).abs() < 0.01 && ev.damage == 10 {
                impacts += 1;
            }
        }
    }
    assert!(
        impacts >= 3,
        "diagonal RocketBombardment missiles survive offscreen descent and impact floor (got {impacts})"
    );
    assert!(
        app.world_mut()
            .query::<&crate::doodads::FirePatch>()
            .iter(app.world())
            .count()
            >= 3,
        "RocketBombardment.MakeEffects scorches craters with FirePatch flames"
    );
}

#[test]
fn brodell_chuck_norris_roundhouse_kick_hops_pauses_bursts_and_launches() {
    let mut app = flat_test_app();
    app.insert_resource(ActiveBroDef(*bro_defs::by_id(3).unwrap()));
    app.insert_resource(ActiveSpecialBuffs::default());
    app.add_message::<Sfx>();
    app.add_message::<VfxEvent>();

    let pe = app
        .world_mut()
        .query_filtered::<Entity, With<Player>>()
        .single(app.world())
        .unwrap();
    app.world_mut()
        .entity_mut(pe)
        .insert(PlayerMelee::default());
    {
        let mut tf = app.world_mut().get_mut::<Transform>(pe).unwrap();
        tf.translation.x = 3.0 * TILE;
        tf.translation.y = 8.0 + SPRITE_OFFSET_Y;
    }

    // Dashing roundhouse kick: grounded + moving right -> row 8 cols 24..=31,
    // frame-2 hop (`yI = 150`), frame-3 pause (`xI = 0`), frame-4 `1.5×` burst,
    // and 5-damage (350+, +460) ChuckRoundhouseKick hitbox!
    step_app(&mut app, PlayerInput::default());
    step_app(
        &mut app,
        PlayerInput {
            move_x: 1.0,
            melee_just_pressed: true,
            ..Default::default()
        },
    );
    let rect = app.world().get::<Sprite>(pe).unwrap().rect.unwrap();
    assert_eq!(rect.min.y, 8.0 * 32.0, "dashing ChuckKick uses row 8");
    assert!(rect.min.x >= 24.0 * 32.0 && rect.min.x <= 31.0 * 32.0);

    let mut saw_hop = false;
    let mut saw_pause = false;
    let mut saw_burst = false;
    let mut saw_kick_hitbox = false;
    for _ in 0..35 {
        step_app(&mut app, PlayerInput::default());
        let p = app.world().get::<Player>(pe).unwrap();
        let b = app.world().resource::<ActiveSpecialBuffs>();
        if p.vel.y > 100.0 {
            saw_hop = true;
        }
        if b.brodell_kick_frame == 3 && p.vel.x.abs() < 1.0 {
            saw_pause = true;
        }
        if b.brodell_kick_frame == 4 && p.vel.x >= 140.0 {
            saw_burst = true;
        }
        if app
            .world_mut()
            .query::<&Bullet>()
            .iter(app.world())
            .any(|bl| {
                bl.def.class == "ChuckRoundhouseKick" && bl.def.damage == 5 && bl.vel.y >= 450.0
            })
        {
            saw_kick_hitbox = true;
        }
    }
    assert!(
        saw_hop,
        "dashing ChuckKick hops upward (`yI = 150`) on frame 2"
    );
    assert!(
        saw_pause,
        "NorrisBro frame 3 pauses horizontal speed (`0.125 s`)"
    );
    assert!(
        saw_burst,
        "NorrisBro frame 4 bursts forward at 1.5x prePauseXI"
    );
    assert!(
        saw_kick_hitbox,
        "PerformRoundHouseKickAttack spawns 5-dmg (350+, 460) launch hitbox"
    );
}

#[test]
fn brohard_dual_smgs_alternate_muzzles_gun_frames_and_skip_3_in_rungun() {
    let mut app = flat_test_app();
    app.insert_resource(ActiveBroDef(*bro_defs::by_id(4).unwrap()));
    app.insert_resource(ActiveSpecialBuffs::default());
    app.add_message::<Sfx>();
    app.add_message::<VfxEvent>();

    let pe = app
        .world_mut()
        .query_filtered::<Entity, With<Player>>()
        .single(app.world())
        .unwrap();
    {
        let mut tf = app.world_mut().get_mut::<Transform>(pe).unwrap();
        tf.translation.x = 64.0;
        tf.translation.y = 8.0 + SPRITE_OFFSET_Y;
    }

    step_app(&mut app, PlayerInput::default());

    // 1) Fire back gun (`frontgun == false` initially): muzzle at X + 4.5, gun_frame == 6!
    for i in 0..3 {
        step_app(
            &mut app,
            PlayerInput {
                fire_held: true,
                fire_just_pressed: i == 0,
                ..Default::default()
            },
        );
    }
    let gun_frame_back = app.world().get::<Player>(pe).unwrap().gun_frame;
    assert_eq!(
        gun_frame_back, 6,
        "back SMG sets gunFrame = 6 (BroHard.FireWeapon)"
    );
    let back_bullet = app
        .world_mut()
        .query::<(&Bullet, &Transform)>()
        .iter(app.world())
        .next()
        .map(|(b, tf)| (tf.translation.truncate(), b.vel, b.def.life))
        .expect("back SMG spawns bullet");
    assert!(
        (back_bullet.0.x - (64.0 + 4.5)).abs() < 0.2 && (back_bullet.0.y - (8.0 + 8.5)).abs() < 0.2,
        "back SMG muzzle at (X + 4.5, Y + 8.5), got {:?}",
        back_bullet.0
    );
    assert!(
        (back_bullet.1.length() - 450.0).abs() < 1.0 && (back_bullet.2 - 0.22).abs() < 0.01,
        "BroHard SMG round speed is 450 px/s, life 0.22 s: {:?}",
        back_bullet
    );

    // 2) Stop firing and verify `BroHard.RunGun` decays 6 -> 5 -> 4 -> 0 (NEVER lands on 3!).
    let mut visited_frames = Vec::new();
    for _ in 0..10 {
        step_app(&mut app, PlayerInput::default());
        visited_frames.push(app.world().get::<Player>(pe).unwrap().gun_frame);
    }
    assert!(
        !visited_frames.contains(&3) && *visited_frames.last().unwrap() == 0,
        "BroHard.RunGun skips gunFrame 3 when decaying back-gun 6->5->4->0: {visited_frames:?}"
    );

    // 3) Fire front gun next: muzzle at X + 12.5, gun_frame == 3!
    for i in 0..3 {
        step_app(
            &mut app,
            PlayerInput {
                fire_held: true,
                fire_just_pressed: i == 0,
                ..Default::default()
            },
        );
    }
    assert_eq!(
        app.world().get::<Player>(pe).unwrap().gun_frame,
        3,
        "front SMG sets gunFrame = 3"
    );
    assert!(
        app.world_mut()
            .query::<&Transform>()
            .iter(app.world())
            .any(|tf| (tf.translation.x - (64.0 + 12.5)).abs() < 0.2),
        "front SMG fires from (X + 12.5, Y + 8.5)"
    );
}

#[test]
fn brohard_flashbang_bfs_cloud_blinds_mooks_around_corners_without_destroying_terrain() {
    let mut app = flat_test_app();
    app.insert_resource(ActiveBroDef(*bro_defs::by_id(4).unwrap()));
    app.insert_resource(ActiveSpecialBuffs::default());
    app.insert_resource(crate::flow::ScreenFlash::default());
    app.add_message::<Explosion>();
    app.add_message::<FlashStun>();
    app.add_message::<FreezePulse>();
    app.add_message::<Sfx>();
    app.add_message::<VfxEvent>();
    app.add_systems(Update, update_grenades.after(update_player));

    // Place a half-height solid wall at col 8 (row 1 only) so the BFS FlashBangCloud
    // has to wrap up and over the cover to blind a Mook at col 9, row 1!
    {
        let mut grid = app.world_mut().resource_mut::<TerrainGrid>();
        grid.cells[1][8] = 1;
    }
    let mook_gun = app.world_mut().spawn_empty().id();
    let mook_ent = app
        .world_mut()
        .spawn((
            crate::doodads::Mook {
                vel: Vec2::ZERO,
                facing: -1.0,
                grounded: true,
                frame: 0,
                frame_counter: 0.0,
                gun_frame: 0,
                fire_timer: 1.0,
                fire_anim: 0.0,
                alive: true,
                home_x: 9.0 * TILE,
                patrol_dir: -1.0,
                gun: mook_gun,
                stun: 0.0,
            },
            crate::doodads::MookExtra {
                hp: 3,
                ..Default::default()
            },
            Transform::from_xyz(9.0 * TILE, 8.0 + 15.0, 0.0),
        ))
        .id();

    // Throw FlashBang, place it right before the wall at col 7, row 1, and detonate.
    step_app(&mut app, PlayerInput::default());
    step_app(
        &mut app,
        PlayerInput {
            special_just_pressed: true,
            ..Default::default()
        },
    );
    for _ in 0..12 {
        step_app(&mut app, PlayerInput::default());
    }
    let fbe = app
        .world_mut()
        .query_filtered::<Entity, With<FlashBangGrenade>>()
        .single(app.world())
        .expect("Bro Hard throws FlashBangGrenade");
    {
        let mut tf = app.world_mut().get_mut::<Transform>(fbe).unwrap();
        tf.translation.x = 7.0 * TILE;
        tf.translation.y = 1.0 * TILE;
        let mut g = app.world_mut().get_mut::<Grenade>(fbe).unwrap();
        g.vel = Vec2::ZERO;
        g.life = 0.01;
    }

    let mut white_puffs = 0usize;
    let mut booms = 0usize;
    for _ in 0..40 {
        step_app(&mut app, PlayerInput::default());
        let mut vr = app.world_mut().resource_mut::<Messages<VfxEvent>>();
        for ev in vr.drain() {
            if matches!(ev, VfxEvent::FlashBangPuff { .. }) {
                white_puffs += 1;
            }
        }
        booms += app
            .world_mut()
            .resource_mut::<Messages<Explosion>>()
            .drain()
            .count();
    }
    assert_eq!(booms, 0, "FlashBang does not destroy terrain");
    assert_eq!(
        app.world().resource::<TerrainGrid>().cells[1][8],
        1,
        "solid wall remains intact"
    );
    assert!(
        white_puffs >= 15,
        "BFS FlashBangCloud emits WhiteBallsExplosion puffs across open cells (got {white_puffs})"
    );
    let mook_stun = app
        .world()
        .get::<crate::doodads::Mook>(mook_ent)
        .unwrap()
        .stun;
    assert!(
        mook_stun >= 8.5,
        "FlashBangCloud wraps around cover to blind Mook for 9.0 s (got stun={mook_stun})"
    );
}

#[test]
fn brohard_pistol_whip_uses_row_8_cols_27_31_lunges_and_cancels_on_fire() {
    let mut app = flat_test_app();
    app.insert_resource(ActiveBroDef(*bro_defs::by_id(4).unwrap()));
    app.insert_resource(ActiveSpecialBuffs::default());
    app.add_message::<Sfx>();
    app.add_message::<VfxEvent>();

    let pe = app
        .world_mut()
        .query_filtered::<Entity, With<Player>>()
        .single(app.world())
        .unwrap();
    app.world_mut()
        .entity_mut(pe)
        .insert(PlayerMelee::default());
    {
        let mut tf = app.world_mut().get_mut::<Transform>(pe).unwrap();
        tf.translation.x = 3.0 * TILE;
        tf.translation.y = 8.0 + SPRITE_OFFSET_Y;
    }

    // Dashing Pistol Whip: row 8 cols 27..=31, forward lunge, 4-dmg (150, 0) hitbox!
    step_app(&mut app, PlayerInput::default());
    step_app(
        &mut app,
        PlayerInput {
            move_x: 1.0,
            melee_just_pressed: true,
            ..Default::default()
        },
    );
    let rect = app.world().get::<Sprite>(pe).unwrap().rect.unwrap();
    assert_eq!(rect.min.y, 8.0 * 32.0, "PistolWhip uses row 8");
    assert!(
        rect.min.x >= 27.0 * 32.0 && rect.min.x <= 31.0 * 32.0,
        "PistolWhip uses cols 27..=31 (got x={})",
        rect.min.x
    );

    let mut saw_lunge = false;
    let mut saw_whip_hitbox = false;
    for _ in 0..20 {
        step_app(&mut app, PlayerInput::default());
        if app.world().get::<Player>(pe).unwrap().vel.x >= 100.0 {
            saw_lunge = true;
        }
        if app
            .world_mut()
            .query::<&Bullet>()
            .iter(app.world())
            .any(|b| b.def.class == "PistolWhip" && b.def.damage == 4 && b.vel.x >= 145.0)
        {
            saw_whip_hitbox = true;
        }
    }
    assert!(
        saw_lunge,
        "dashing PistolWhip lunges forward via RunKnifeMeleeMovement"
    );
    assert!(
        saw_whip_hitbox,
        "PerformPistolWhip spawns 4-dmg (150, 0) hitbox on frame 3"
    );

    // Start another Pistol Whip and verify Fire cancels it immediately into Dual SMGs.
    step_app(
        &mut app,
        PlayerInput {
            melee_just_pressed: true,
            ..Default::default()
        },
    );
    assert!(
        app.world()
            .resource::<ActiveSpecialBuffs>()
            .brohard_whip_active
    );
    for i in 0..2 {
        step_app(
            &mut app,
            PlayerInput {
                fire_held: true,
                fire_just_pressed: i == 0,
                ..Default::default()
            },
        );
    }
    assert!(
        !app.world()
            .resource::<ActiveSpecialBuffs>()
            .brohard_whip_active,
        "Fire cancels active PistolWhip immediately"
    );
}

#[test]
fn snake_dual_silenced_smgs_and_hang_glider_aerodynamics() {
    let mut app = flat_test_app();
    app.insert_resource(ActiveBroDef(*bro_defs::by_id(9).unwrap()));
    app.insert_resource(ActiveSpecialBuffs::default());
    app.add_message::<Sfx>();
    app.add_message::<VfxEvent>();

    let pe = app
        .world_mut()
        .query_filtered::<Entity, With<Player>>()
        .single(app.world())
        .unwrap();
    {
        let mut tf = app.world_mut().get_mut::<Transform>(pe).unwrap();
        tf.translation.x = 64.0;
        tf.translation.y = 8.0 + SPRITE_OFFSET_Y;
    }

    // 1) Silenced dual MAC-10s: alternating gun_frame (6 vs 3) and 750 px/s BulletBroHard!
    step_app(&mut app, PlayerInput::default());
    for i in 0..3 {
        step_app(
            &mut app,
            PlayerInput {
                fire_held: true,
                fire_just_pressed: i == 0,
                ..Default::default()
            },
        );
    }
    assert_eq!(
        app.world().get::<Player>(pe).unwrap().gun_frame,
        6,
        "Snake back MAC-10 sets gunFrame = 6"
    );
    let b0 = app
        .world_mut()
        .query::<&Bullet>()
        .iter(app.world())
        .next()
        .expect("Snake spawns BulletBroHard");
    assert!(
        (b0.vel.length() - 750.0).abs() < 2.0 && (b0.def.life - 0.07).abs() < 0.005,
        "BulletBroHard (runProjectileCount=5) flies at 750 px/s for 0.07 s (got vel={:?}, life={})",
        b0.vel,
        b0.def.life
    );

    // 2) Hang Glider: launch high in air descending, hold Jump -> activates glider (row 9 cols 0..=18),
    //    holding Up pitches nose up, and firing folds the glider cleanly!
    {
        let mut tf = app.world_mut().get_mut::<Transform>(pe).unwrap();
        tf.translation.y = 140.0 + SPRITE_OFFSET_Y;
        let mut p = app.world_mut().get_mut::<Player>(pe).unwrap();
        p.grounded = false;
        p.vel = Vec2::new(140.0, -90.0);
    }
    step_app(
        &mut app,
        PlayerInput {
            jump_held: true,
            move_y: 1.0,
            ..Default::default()
        },
    );
    assert!(
        app.world()
            .resource::<ActiveSpecialBuffs>()
            .snake_glider_active,
        "holding Jump while falling deploys Snake's Hang Glider"
    );
    let rect = app.world().get::<Sprite>(pe).unwrap().rect.unwrap();
    assert_eq!(rect.min.y, 9.0 * 32.0, "Hang Glider uses row 9");
    assert!(
        rect.min.x <= 18.0 * 32.0,
        "Hang Glider uses 19 pitch cols 0..=18 (got x={})",
        rect.min.x
    );
    let vy_before = app.world().get::<Player>(pe).unwrap().vel.y;
    for _ in 0..8 {
        step_app(
            &mut app,
            PlayerInput {
                jump_held: true,
                move_y: 1.0,
                ..Default::default()
            },
        );
    }
    let vy_after = app.world().get::<Player>(pe).unwrap().vel.y;
    assert!(
        vy_after > vy_before,
        "holding Up while gliding pitches nose up (vy {vy_before} -> {vy_after})"
    );
}

#[test]
fn snake_hologram_floor_activation_flipping_off_teleport_and_lethal_autosave() {
    let mut app = flat_test_app();
    app.insert_resource(ActiveBroDef(*bro_defs::by_id(9).unwrap()));
    app.insert_resource(ActiveSpecialBuffs::default());
    app.insert_resource(PlayerLives(1));
    app.insert_resource(PendingBroSwitch::default());
    app.insert_resource(crate::cutscene::CutsceneQueue(None));
    app.insert_resource(crate::cutscene::SeenIntros::default());
    app.insert_resource(crate::flow::MissionFail::default());
    app.insert_resource(crate::flow::ScreenFlash::default());
    app.insert_resource(crate::assets::HudSprites {
        avatar: Handle::default(),
        fire_avatar_1: Handle::default(),
        fire_avatar_2: Handle::default(),
        dead_avatar: Handle::default(),
        alt_avatar: None,
        grenade: Handle::default(),
        rescue_circle: Handle::default(),
        rescue_plus1: Handle::default(),
        rescue_arrow: Handle::default(),
        lives: Vec::new(),
        white: Handle::default(),
    });
    app.add_message::<Explosion>();
    app.add_message::<FlashStun>();
    app.add_message::<FreezePulse>();
    app.add_message::<Sfx>();
    app.add_message::<VfxEvent>();
    app.add_systems(
        Update,
        (
            update_special_retriggers.before(update_player),
            update_grenades.after(update_player),
            update_hologram_decoys.after(update_grenades),
            update_player_life.after(update_hologram_decoys),
        ),
    );

    let pe = app
        .world_mut()
        .query_filtered::<Entity, With<Player>>()
        .single(app.world())
        .unwrap();
    app.world_mut().entity_mut(pe).insert(PlayerLife::default());
    {
        let mut tf = app.world_mut().get_mut::<Transform>(pe).unwrap();
        tf.translation.x = 48.0;
        tf.translation.y = 8.0 + SPRITE_OFFSET_Y;
    }

    // 1) Throw GrenadeHologram: lands on floor -> immediately activates 15s dancing HologramDecoy!
    step_app(&mut app, PlayerInput::default());
    step_app(
        &mut app,
        PlayerInput {
            special_just_pressed: true,
            ..Default::default()
        },
    );
    for _ in 0..55 {
        step_app(&mut app, PlayerInput::default());
    }
    let holo_x = {
        let mut q = app
            .world_mut()
            .query::<(&HologramDecoy, &SnakeHoloDance, &Transform)>();
        let (hd, _, tf) = q
            .single(app.world())
            .expect("GrenadeHologram activates 28-frame dancing HologramDecoy on floor touch");
        assert!(hd.timer > 12.0, "activated hologram has 15s life");
        tf.translation.x
    };
    assert!(
        holo_x > 120.0,
        "hologram grenade landed far ahead of Snake (x={holo_x})"
    );

    // 2) Set ammo to 0 and press Special: flips off (row 10 cols 25..=28), spawns ghost,
    //    warps to holo_x after 0.75 s with a 20-dmg / 16-px telefrag Explosion!
    app.world_mut().get_mut::<Player>(pe).unwrap().special_ammo = 0;
    step_app(
        &mut app,
        PlayerInput {
            special_just_pressed: true,
            ..Default::default()
        },
    );
    let flip_rect = app.world().get::<Sprite>(pe).unwrap().rect.unwrap();
    assert_eq!(
        flip_rect.min.y,
        10.0 * 32.0,
        "2nd Special plays Snake's flipping-off taunt (row 10)"
    );
    assert!(flip_rect.min.x >= 25.0 * 32.0);

    let mut saw_ghost = false;
    let mut saw_telefrag = false;
    for _ in 0..80 {
        step_app(&mut app, PlayerInput::default());
        if app
            .world_mut()
            .query::<&SnakeHoloGhost>()
            .iter(app.world())
            .count()
            > 0
        {
            saw_ghost = true;
        }
        let mut br = app.world_mut().resource_mut::<Messages<Explosion>>();
        for ev in br.drain() {
            if (ev.radius - 16.0).abs() < 0.01 && ev.damage == 20 {
                saw_telefrag = true;
            }
        }
    }
    assert!(saw_ghost, "teleport spawns fading cyan SnakeHoloGhost");
    assert!(saw_telefrag, "arrival emits 20-dmg / 16-px telefrag burst");
    let final_x = app.world().get::<Transform>(pe).unwrap().translation.x;
    assert!(
        (final_x - holo_x).abs() < 3.0,
        "Snake warped to hologram x={holo_x}, got {final_x}"
    );

    // 3) Auto-save on lethal damage (`SnakeBroskin.Damage`): spawn a new HologramDecoy at x=80,
    //    mark Snake dead -> update_player_life cancels death and auto-teleports Snake to x=80!
    app.world_mut().spawn((
        HologramDecoy { timer: 10.0 },
        SnakeHoloDance::default(),
        Sprite::default(),
        Transform::from_xyz(80.0, 8.0 + SPRITE_OFFSET_Y - 4.0, Z_BULLET - 0.1),
    ));
    step_app(&mut app, PlayerInput::default());
    {
        let mut l = app.world_mut().get_mut::<PlayerLife>(pe).unwrap();
        l.dead = true;
        l.hit_applied = false;
    }
    for _ in 0..55 {
        step_app(&mut app, PlayerInput::default());
    }
    assert!(
        !app.world().get::<PlayerLife>(pe).unwrap().dead,
        "active Hologram auto-saves Snake from lethal damage!"
    );
    assert_eq!(app.world().resource::<PlayerLives>().0, 1);
    let saved_x = app.world().get::<Transform>(pe).unwrap().translation.x;
    assert!(
        (saved_x - 80.0).abs() < 3.0,
        "auto-save warps Snake to hologram x=80, got {saved_x}"
    );
}

#[test]
fn snake_spiked_baseball_bat_melee_uses_row_9_lunges_and_launches_homerun() {
    let mut app = flat_test_app();
    app.insert_resource(ActiveBroDef(*bro_defs::by_id(9).unwrap()));
    app.insert_resource(ActiveSpecialBuffs::default());
    app.add_message::<Sfx>();
    app.add_message::<VfxEvent>();

    let pe = app
        .world_mut()
        .query_filtered::<Entity, With<Player>>()
        .single(app.world())
        .unwrap();
    app.world_mut()
        .entity_mut(pe)
        .insert(PlayerMelee::default());
    {
        let mut tf = app.world_mut().get_mut::<Transform>(pe).unwrap();
        tf.translation.x = 3.0 * TILE;
        tf.translation.y = 8.0 + SPRITE_OFFSET_Y;
    }

    step_app(&mut app, PlayerInput::default());
    step_app(
        &mut app,
        PlayerInput {
            move_x: 1.0,
            melee_just_pressed: true,
            ..Default::default()
        },
    );
    let rect = app.world().get::<Sprite>(pe).unwrap().rect.unwrap();
    assert_eq!(rect.min.y, 9.0 * 32.0, "Spiked Baseball Bat uses row 9");
    assert!(
        rect.min.x >= 24.0 * 32.0 && rect.min.x <= 31.0 * 32.0,
        "Spiked Baseball Bat uses cols 24..=31 (got x={})",
        rect.min.x
    );

    let mut saw_lunge = false;
    let mut saw_bat_hitbox = false;
    for _ in 0..25 {
        step_app(&mut app, PlayerInput::default());
        if app.world().get::<Player>(pe).unwrap().vel.x >= 100.0 {
            saw_lunge = true;
        }
        if app
            .world_mut()
            .query::<&Bullet>()
            .iter(app.world())
            .any(|b| {
                b.def.class == "SnakeBaseballBat"
                    && b.def.damage == 5
                    && b.vel.x >= 440.0
                    && b.vel.y >= 210.0
            })
        {
            saw_bat_hitbox = true;
        }
    }
    assert!(
        saw_lunge,
        "dashing bat swing lunges forward on frames 2..=4"
    );
    assert!(
        saw_bat_hitbox,
        "PerformBaseBallBatHit spawns 5-dmg (450, 220) home-run hitbox"
    );
}

#[test]
fn boondock_dual_pistols_auto_spawns_murphy_and_doubles_firepower() {
    let mut app = flat_test_app();
    app.insert_resource(ActiveBroDef(bro_defs::BROS[15]));
    app.insert_resource(ActiveSpecialBuffs::default());
    app.add_systems(Update, update_boondock_companions.after(update_player));
    let pe = app
        .world_mut()
        .query_filtered::<Entity, With<Player>>()
        .single(app.world())
        .unwrap();
    app.world_mut()
        .entity_mut(pe)
        .insert(PlayerMelee::default());
    {
        let mut tf = app.world_mut().get_mut::<Transform>(pe).unwrap();
        tf.translation.x = 6.0 * TILE;
        tf.translation.y = 8.0 + SPRITE_OFFSET_Y;
    }

    // 1) First live frame auto-spawns Trailing Bro (Murphy) behind Lead Bro!
    step_app(&mut app, PlayerInput::default());
    let trails: Vec<_> = app
        .world_mut()
        .query::<&BoondockCompanion>()
        .iter(app.world())
        .collect();
    assert_eq!(
        trails.len(),
        1,
        "BoondockBro.Start auto-spawns Trailing Bro (Murphy)"
    );
    assert_eq!(trails[0].kind, BoondockCompanionKind::TrailingBro);
    assert!(
        trails[0].gun_entity.is_some(),
        "Trailing Bro spawns its own child gun sprite"
    );

    // 2) Holding Fire: Lead Bro alternates gunFrame 3 vs 6, AND Trailing Bro
    // mirrors dual-pistol fire after the 0.15s CopyCat delay!
    let mut saw_front = false;
    let mut saw_back = false;
    for i in 0..24 {
        step_app(
            &mut app,
            PlayerInput {
                fire_held: true,
                fire_just_pressed: i == 0,
                ..Default::default()
            },
        );
        let gf = app.world().get::<Player>(pe).unwrap().gun_frame;
        if gf == 3 {
            saw_front = true;
        }
        if gf == 6 {
            saw_back = true;
        }
    }
    assert!(
        saw_front && saw_back,
        "BoondockBro alternates front (gunFrame 3) and back (gunFrame 6) dual pistols"
    );
    let bullets: Vec<_> = app
        .world_mut()
        .query::<&Bullet>()
        .iter(app.world())
        .filter(|b| b.def.class == "BulletRambro" && b.def.damage == 1)
        .collect();
    assert!(
        bullets.len() >= 4,
        "both Connor and Murphy fire together (got {} live bullets)",
        bullets.len()
    );

    // 3) Custom PistolWhipBro melee uses row 8 cols 27..=31!
    step_app(
        &mut app,
        PlayerInput {
            melee_just_pressed: true,
            ..Default::default()
        },
    );
    let rect = app.world().get::<Sprite>(pe).unwrap().rect.unwrap();
    assert_eq!(
        rect.min.y,
        8.0 * 32.0,
        "BoondockBro inherits PistolWhipBro row 8"
    );
    assert!(
        rect.min.x >= 27.0 * 32.0 && rect.min.x <= 31.0 * 32.0,
        "BoondockBro melee uses cols 27..=31"
    );
}

#[test]
fn boondock_brother_promotion_and_enraged_4x_fire_rate_on_death() {
    let mut app = flat_test_app();
    app.insert_resource(ActiveBroDef(bro_defs::BROS[15]));
    app.insert_resource(ActiveSpecialBuffs::default());
    app.insert_resource(PlayerLives(2));
    app.insert_resource(crate::assets::HudSprites {
        avatar: Handle::default(),
        fire_avatar_1: Handle::default(),
        fire_avatar_2: Handle::default(),
        alt_avatar: None,
        dead_avatar: Handle::default(),
        grenade: Handle::default(),
        white: Handle::default(),
        rescue_circle: Handle::default(),
        rescue_plus1: Handle::default(),
        rescue_arrow: Handle::default(),
        lives: vec![Handle::default(); 10],
    });
    app.insert_resource(PendingBroSwitch::default());
    app.insert_resource(crate::cutscene::CutsceneQueue(None));
    app.insert_resource(crate::cutscene::SeenIntros::default());
    app.insert_resource(crate::flow::MissionFail::default());
    app.insert_resource(crate::flow::ScreenFlash::default());
    app.add_systems(
        Update,
        (update_boondock_companions, update_player_life)
            .chain()
            .after(update_player),
    );
    let pe = app
        .world_mut()
        .query_filtered::<Entity, With<Player>>()
        .single(app.world())
        .unwrap();
    app.world_mut().entity_mut(pe).insert(PlayerLife::default());
    {
        let mut tf = app.world_mut().get_mut::<Transform>(pe).unwrap();
        tf.translation.x = 6.0 * TILE;
        tf.translation.y = 8.0 + SPRITE_OFFSET_Y;
    }

    // Auto-spawn Murphy, then apply lethal damage to Lead Bro (Connor)!
    step_app(&mut app, PlayerInput::default());
    assert!(
        app.world()
            .resource::<ActiveSpecialBuffs>()
            .boondock_trail_alive
    );
    app.world_mut().get_mut::<PlayerLife>(pe).unwrap().dead = true;
    step_app(&mut app, PlayerInput::default());
    step_app(&mut app, PlayerInput::default());

    assert_eq!(
        app.world().resource::<PlayerLives>().0,
        2,
        "SwitchToLeadBro promotes Murphy without spending a player life!"
    );
    assert!(
        !app.world().get::<PlayerLife>(pe).unwrap().dead,
        "promoted brother continues fighting alive"
    );
    let b = app.world().resource::<ActiveSpecialBuffs>();
    assert!(
        b.boondock_lead_is_murphy && !b.boondock_trail_alive,
        "Lead Bro promoted to Murphy and old trailing companion consumed"
    );
    assert!(
        b.boondock_enraged_timer > 5.0,
        "SwitchToLeadBro triggers 5.6s ENRAGED MODE (timer={})",
        b.boondock_enraged_timer
    );

    // Advance past the 0.6s rage-shake freeze, then hold Fire for 0.25s -> 4x fire rate (~6 shots)!
    for _ in 0..42 {
        step_app(&mut app, PlayerInput::default());
    }
    let b_after_freeze = app
        .world()
        .resource::<ActiveSpecialBuffs>()
        .boondock_enraged_timer;
    assert!(
        b_after_freeze > 4.0 && b_after_freeze <= 5.0,
        "past rage freeze, still enraged (timer={b_after_freeze})"
    );
    for i in 0..16 {
        step_app(
            &mut app,
            PlayerInput {
                fire_held: true,
                fire_just_pressed: i == 0,
                ..Default::default()
            },
        );
    }
    let rage_bullets = app
        .world_mut()
        .query::<&Bullet>()
        .iter(app.world())
        .filter(|b| b.def.class == "BulletRambro")
        .count();
    assert!(
        rage_bullets >= 5,
        "ENRAGED 4x fire rate (0.0375s) fires >= 5 rounds in 0.25s (got {rage_bullets})"
    );
}

#[test]
fn boondock_dual_mode_special_resurrects_fallen_bro_and_summons_aggro_billy_connolly() {
    let mut app = flat_test_app();
    app.insert_resource(ActiveBroDef(bro_defs::BROS[15]));
    app.insert_resource(ActiveSpecialBuffs::default());
    app.add_systems(Update, update_boondock_companions.after(update_player));
    let pe = app
        .world_mut()
        .query_filtered::<Entity, With<Player>>()
        .single(app.world())
        .unwrap();
    {
        let mut tf = app.world_mut().get_mut::<Transform>(pe).unwrap();
        tf.translation.x = 5.0 * TILE;
        tf.translation.y = 8.0 + SPRITE_OFFSET_Y;
        let mut p = app.world_mut().get_mut::<Player>(pe).unwrap();
        p.special_ammo = 2;
    }

    // 1) Auto-spawn Trailing Bro, then despawn it to simulate fallen brother.
    step_app(&mut app, PlayerInput::default());
    let trail_ent: Entity = app
        .world_mut()
        .query_filtered::<Entity, With<BoondockCompanion>>()
        .single(app.world())
        .unwrap();
    app.world_mut().entity_mut(trail_ent).despawn();
    step_app(&mut app, PlayerInput::default());
    assert!(
        !app.world()
            .resource::<ActiveSpecialBuffs>()
            .boondock_trail_alive
    );

    // 2) Special while alone resurrects the fallen brother!
    step_app(
        &mut app,
        PlayerInput {
            special_just_pressed: true,
            ..Default::default()
        },
    );
    for _ in 0..26 {
        step_app(&mut app, PlayerInput::default());
    }
    assert!(
        app.world()
            .resource::<ActiveSpecialBuffs>()
            .boondock_trail_alive,
        "BoondockBro.UseSpecial resurrects fallen brother when alone"
    );
    assert_eq!(app.world().get::<Player>(pe).unwrap().special_ammo, 1);

    // 3) Special while both brothers are alive summons Father Il Duce (BillyConnolly)!
    // Place a live Mook within 140 px so Billy immediately enters Aggro and shoots 5-dmg rounds!
    let dummy_gun = app.world_mut().spawn_empty().id();
    app.world_mut().spawn((
        crate::doodads::Mook {
            vel: Vec2::ZERO,
            facing: -1.0,
            grounded: true,
            frame: 0,
            frame_counter: 0.0,
            gun_frame: 0,
            fire_timer: 1.0,
            fire_anim: 0.0,
            alive: true,
            home_x: 11.0 * TILE,
            patrol_dir: -1.0,
            gun: dummy_gun,
            stun: 0.0,
        },
        Transform::from_xyz(11.0 * TILE, 8.0 + SPRITE_OFFSET_Y, Z_PLAYER),
    ));
    step_app(
        &mut app,
        PlayerInput {
            special_just_pressed: true,
            ..Default::default()
        },
    );
    let mut saw_billy_heavy_shot = false;
    for _ in 0..35 {
        step_app(&mut app, PlayerInput::default());
        if app
            .world_mut()
            .query::<&Bullet>()
            .iter(app.world())
            .any(|b| b.def.class == "BulletRambro" && b.def.damage == 5)
        {
            saw_billy_heavy_shot = true;
        }
    }
    assert!(
        app.world()
            .resource::<ActiveSpecialBuffs>()
            .boondock_connolly_alive,
        "BoondockBro.UseSpecial summons BillyConnolly when both brothers are alive"
    );
    assert!(
        saw_billy_heavy_shot,
        "BillyConnolly enters Aggro within 140px and fires heavy damage=5 pistol rounds"
    );

    // 4) Enemy bullet hits BillyConnolly -> Billy dies and enrages the brothers!
    let mut billy_pos = Vec2::ZERO;
    for (mut c, mut tf) in app
        .world_mut()
        .query::<(&mut BoondockCompanion, &mut Transform)>()
        .iter_mut(app.world_mut())
    {
        if c.kind == BoondockCompanionKind::BillyConnolly {
            c.invuln = 0.0;
            tf.translation.x = 12.0 * TILE;
            billy_pos = tf.translation.truncate();
        }
    }
    app.world_mut().spawn((
        crate::doodads::EnemyBullet {
            vel: Vec2::ZERO,
            life: 1.0,
        },
        Transform::from_xyz(billy_pos.x, billy_pos.y - 2.0, Z_BULLET),
    ));
    step_app(&mut app, PlayerInput::default());
    let b = app.world().resource::<ActiveSpecialBuffs>();
    assert!(
        !b.boondock_connolly_alive,
        "EnemyBullet kills BillyConnolly"
    );
    assert!(
        b.boondock_enraged_timer > 5.0,
        "BillyConnolly.ReduceLives triggers 5.6s ENRAGED MODE on surviving brothers!"
    );
}

#[test]
fn brochete_double_throw_run_gun_and_impaling_wall_slam_unimpale() {
    let mut app = flat_test_app();
    // Place a solid wall at col 10 so the impaled Mook slams into it and gibs!
    {
        let mut grid = app.world_mut().resource_mut::<TerrainGrid>();
        for row in grid.cells.iter_mut().take(6).skip(1) {
            row[10] = 1;
        }
    }
    app.insert_resource(ActiveBroDef(bro_defs::BROS[16]));
    app.insert_resource(ActiveSpecialBuffs::default());
    app.add_message::<Explosion>();
    app.add_message::<Sfx>();
    app.add_message::<VfxEvent>();
    app.add_systems(
        Update,
        (update_brochete_machetes, update_bullets)
            .chain()
            .after(update_player),
    );
    let pe = app
        .world_mut()
        .query_filtered::<Entity, With<Player>>()
        .single(app.world())
        .unwrap();
    {
        let mut tf = app.world_mut().get_mut::<Transform>(pe).unwrap();
        tf.translation.x = 3.0 * TILE;
        tf.translation.y = 8.0 + SPRITE_OFFSET_Y;
    }

    // Spawn a regular Mook at col 6 between Brochete (col 3) and the wall (col 10).
    let dummy_gun = app.world_mut().spawn_empty().id();
    let mook_ent = app
        .world_mut()
        .spawn((
            crate::doodads::Mook {
                vel: Vec2::ZERO,
                facing: -1.0,
                grounded: true,
                frame: 0,
                frame_counter: 0.0,
                gun_frame: 0,
                fire_timer: 1.0,
                fire_anim: 0.0,
                alive: true,
                home_x: 6.0 * TILE,
                patrol_dir: -1.0,
                gun: dummy_gun,
                stun: 0.0,
            },
            crate::doodads::MookExtra {
                hp: 3,
                ..Default::default()
            },
            Transform::from_xyz(6.0 * TILE, 8.0 + SPRITE_OFFSET_Y, Z_PLAYER),
            Visibility::Inherited,
        ))
        .id();

    // Hold Fire across 3 frames (~0.05s > GUN_ANIM_STEP) -> gunFrame = 9 -> RunGun throws TWO machetes!
    step_app(&mut app, PlayerInput::default());
    for i in 0..3 {
        step_app(
            &mut app,
            PlayerInput {
                fire_held: true,
                fire_just_pressed: i == 0,
                ..Default::default()
            },
        );
    }
    assert_eq!(
        app.world().get::<Player>(pe).unwrap().gun_frame,
        9,
        "Brochete.UseFire starts 9-frame double-throw swing"
    );

    let mut max_live_machetes = 0usize;
    let mut saw_impaled = false;
    for _ in 0..45 {
        step_app(&mut app, PlayerInput::default());
        let cnt = app
            .world_mut()
            .query::<&MacheteProjectile>()
            .iter(app.world())
            .count();
        max_live_machetes = max_live_machetes.max(cnt);
        if app.world().get::<MacheteImpaled>(mook_ent).is_some() {
            saw_impaled = true;
        }
    }
    assert!(
        max_live_machetes >= 2,
        "single Brochete throw releases 2 machetes (gunFrame 7 and 3), saw {max_live_machetes}"
    );
    assert!(
        saw_impaled,
        "BrocheteMachete impales non-heavy Mook and drags it forward"
    );
    assert!(
        !app.world()
            .get::<crate::doodads::Mook>(mook_ent)
            .unwrap()
            .alive,
        "wall-slam Unimpale(8) kills and gibs the impaled Mook"
    );
}

#[test]
fn brochete_steerable_8way_super_machete_spray_and_afterimage_trails() {
    let mut app = flat_test_app();
    app.insert_resource(ActiveBroDef(bro_defs::BROS[16]));
    app.insert_resource(ActiveSpecialBuffs::default());
    app.add_message::<Explosion>();
    app.add_message::<Sfx>();
    app.add_message::<VfxEvent>();
    app.add_systems(
        Update,
        (update_brochete_machetes, update_bullets)
            .chain()
            .after(update_player),
    );
    let pe = app
        .world_mut()
        .query_filtered::<Entity, With<Player>>()
        .single(app.world())
        .unwrap();
    {
        let mut tf = app.world_mut().get_mut::<Transform>(pe).unwrap();
        tf.translation.x = 5.0 * TILE;
        tf.translation.y = 4.0 * TILE + SPRITE_OFFSET_Y;
        app.world_mut().get_mut::<Player>(pe).unwrap().special_ammo = 3;
    }

    // Trigger Special mid-air while steering Up -> suspends mid-air, steers upward,
    // throws >= 12 superMachetes at 400 px/s with fading MacheteAfterimage trails!
    step_app(
        &mut app,
        PlayerInput {
            special_just_pressed: true,
            ..Default::default()
        },
    );
    let y_start = app.world().get::<Transform>(pe).unwrap().translation.y;
    let mut saw_row7 = false;
    let mut saw_upward_super = false;
    let mut saw_afterimage = false;
    let mut total_spawned = 0usize;
    let mut seen: std::collections::HashSet<Entity> = std::collections::HashSet::new();

    for _ in 0..50 {
        step_app(
            &mut app,
            PlayerInput {
                move_y: 1.0,
                ..Default::default()
            },
        );
        if app
            .world()
            .resource::<ActiveSpecialBuffs>()
            .brochete_spray_active
        {
            let rect = app.world().get::<Sprite>(pe).unwrap().rect.unwrap();
            if (rect.min.y - 7.0 * 32.0).abs() < 0.1 {
                saw_row7 = true;
            }
            let y_now = app.world().get::<Transform>(pe).unwrap().translation.y;
            assert!(
                (y_now - y_start).abs() < 1.0,
                "Brochete suspends mid-air during machete spray (y {y_start} -> {y_now})"
            );
        }
        for (e, b, mp) in app
            .world_mut()
            .query::<(Entity, &Bullet, &MacheteProjectile)>()
            .iter(app.world())
        {
            if mp.super_machete && seen.insert(e) {
                total_spawned += 1;
                if b.vel.y > 200.0 && b.vel.length() > 380.0 {
                    saw_upward_super = true;
                }
            }
        }
        if app
            .world_mut()
            .query::<&MacheteAfterimage>()
            .iter(app.world())
            .next()
            .is_some()
        {
            saw_afterimage = true;
        }
    }
    assert!(
        saw_row7,
        "Brochete.AnimateSpecial renders directional row 7 frames"
    );
    assert!(
        total_spawned >= 12,
        "knifeSprayCount=6 throws >= 12 super-machetes (got {total_spawned})"
    );
    assert!(
        saw_upward_super,
        "holding Up during spray smoothly steers 400 px/s super-machetes upward"
    );
    assert!(
        saw_afterimage,
        "superMachete RunTrail spawns fading MacheteAfterimage ghosts every 12 px"
    );
    assert_eq!(
        app.world().get::<Player>(pe).unwrap().special_ammo,
        2,
        "completing spray spends 1 special ammo (3 -> 2)"
    );
}

#[test]
fn brochete_disembowel_custom_melee_uses_row_8_lunges_and_deals_25_damage() {
    let mut app = flat_test_app();
    app.insert_resource(ActiveBroDef(bro_defs::BROS[16]));
    app.insert_resource(ActiveSpecialBuffs::default());
    app.add_message::<Sfx>();
    app.add_message::<VfxEvent>();

    let pe = app
        .world_mut()
        .query_filtered::<Entity, With<Player>>()
        .single(app.world())
        .unwrap();
    app.world_mut()
        .entity_mut(pe)
        .insert(PlayerMelee::default());
    {
        let mut tf = app.world_mut().get_mut::<Transform>(pe).unwrap();
        tf.translation.x = 4.0 * TILE;
        tf.translation.y = 8.0 + SPRITE_OFFSET_Y;
    }

    step_app(&mut app, PlayerInput::default());
    step_app(
        &mut app,
        PlayerInput {
            move_x: 1.0,
            melee_just_pressed: true,
            ..Default::default()
        },
    );
    let rect = app.world().get::<Sprite>(pe).unwrap().rect.unwrap();
    assert_eq!(
        rect.min.y,
        8.0 * 32.0,
        "Brochete disembowel melee uses row 8"
    );
    assert!(
        rect.min.x >= 25.0 * 32.0 && rect.min.x <= 31.0 * 32.0,
        "Brochete melee uses cols 25..=31 (got x={})",
        rect.min.x
    );

    let mut saw_lunge = false;
    let mut saw_disembowel = false;
    for _ in 0..28 {
        step_app(&mut app, PlayerInput::default());
        if app.world().get::<Player>(pe).unwrap().vel.x >= 200.0 {
            saw_lunge = true;
        }
        if app
            .world_mut()
            .query::<&Bullet>()
            .iter(app.world())
            .any(|b| b.def.class == "BrocheteDisembowel" && b.def.damage == 25)
        {
            saw_disembowel = true;
        }
    }
    assert!(saw_lunge, "dashing disembowel lunges forward at 2.0x speed");
    assert!(
        saw_disembowel,
        "PerformDisembowelAttack emits 25-damage disembowelment slash hitbox"
    );
}

#[test]
fn extra_sheets_fall_back_to_base_sheet() {
    let id = usize::MAX;
    let specs = crate::assets::extra_sheets(id);
    assert!(
        !specs.is_empty(),
        "test sentinel id must register extra sheets"
    );
    let root = std::env::temp_dir().join(format!(
        "broforce_rs_empty_extra_sheets_{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).expect("create empty temp dir");

    let mut def = bro_defs::BROS[0];
    def.id = id;
    let mut images = Assets::<Image>::default();
    let sprites = PlayerSprites::load(&root, &mut images, &def);
    let _ = std::fs::remove_dir_all(&root);

    assert_eq!(sprites.extra.len(), specs.len());
    for (handle, &(_, base)) in sprites.extra.iter().zip(specs.iter()) {
        let expected = match base {
            crate::assets::ExtraBase::Body => &sprites.body,
            crate::assets::ExtraBase::Gun => &sprites.gun,
        };
        assert_eq!(handle, expected);
    }
}

#[test]
fn bro_hooks_leave_opening_roster_untouched() {
    #[derive(Resource, Default)]
    struct Checked(usize);

    fn verify_hooks(
        mut commands: Commands,
        sprites: Res<PlayerSprites>,
        mut grid: ResMut<TerrainGrid>,
        mut fb: PlayerFeedback,
        input: Res<PlayerInput>,
        mut checked: ResMut<Checked>,
    ) {
        let mut rng = 1u32;
        let mut life = PlayerLife::default();
        let mut player = Player {
            spawn: Vec2::new(48.0, 8.0),
            vel: Vec2::ZERO,
            facing: 1.0,
            grounded: true,
            ducking: false,
            on_ladder: false,
            wall_dir: 0,
            action: Action::Idle,
            frame: 0,
            frame_counter: 0.0,
            frame_rate: IDLE_FRAME_RATE,
            coyote: 0.0,
            jump_buffer: 0.0,
            jump_hold: 0.0,
            fire_counter: 0.0,
            was_fire: false,
            gun_frame: 0,
            gun_counter: 0.0,
            knife_hand: 0,
            last_knife_stab_y: 0.0,
            special_ammo: 3,
            using_special: false,
            special_thrown: false,
        };
        for id in 0..=15 {
            let def = bro_defs::BROS[id];
            {
                let b = fb.buffs.as_deref().unwrap();
                assert_eq!(
                    crate::player::bros::stat_scale(id, b),
                    (1.0, 1.0),
                    "id={id}"
                );
                assert_eq!(
                    crate::player::bros::body_look(id, b, &player),
                    None,
                    "id={id}"
                );
            }
            let mut ctx = crate::player::bros::BroCtx {
                commands: &mut commands,
                player: &mut player,
                def: &def,
                sprites: &sprites,
                grid: &mut grid,
                fb: &mut fb,
                input: &input,
                life: Some(&mut life),
                rng: &mut rng,
                pos: Vec2::new(48.0, 8.0),
                t: 1.0 / 60.0,
            };
            assert!(
                !crate::player::bros::run_special(&mut ctx),
                "run_special id={id}"
            );
            assert!(
                !crate::player::bros::run_primary(&mut ctx),
                "run_primary id={id}"
            );
            // MacBrover has the shared `BroBase` punch.
            assert_eq!(
                crate::player::bros::start_melee(&mut ctx),
                id == 5,
                "start_melee id={id}"
            );
            checked.0 += 1;
        }
    }

    let mut app = flat_test_app();
    app.insert_resource(ActiveSpecialBuffs::default());
    app.insert_resource(Checked::default());
    app.add_systems(Update, verify_hooks);
    app.update();
    assert_eq!(app.world().resource::<Checked>().0, 16);
}

#[test]
fn strike_box_uses_its_own_half_extents() {
    let mut app = bro_app(0);
    step_app(&mut app, PlayerInput::default());

    let near = spawn_mook(&mut app, Vec2::new(114.0, 8.0), 1);
    let far = spawn_mook(&mut app, Vec2::new(130.0, 8.0), 1);
    let strike = {
        let mut cmds = app.world_mut().commands();
        crate::player::bros::spawn_strike(
            &mut cmds,
            "test_strike",
            Vec2::new(100.0, 8.0 + SPRITE_OFFSET_Y - 2.0),
            Vec2::new(6.0, 12.0),
            4,
            8,
            Vec2::new(250.0, 250.0),
        )
    };
    app.world_mut().flush();

    step_app(&mut app, PlayerInput::default());

    assert!(
        app.world().get_entity(near).is_err(),
        "Mook 14 px away horizontally must be killed by half (6, 12)"
    );
    assert!(
        app.world().get_entity(far).is_ok(),
        "Mook 30 px away horizontally must survive"
    );
    assert!(
        app.world().get_entity(strike).is_err(),
        "StrikeBox must despawn in update_bullets"
    );
    let strikes = app.world().resource::<StrikeHits>();
    assert_eq!(strikes.hits.len(), 1);
    assert_eq!(strikes.hits[0].tag, "test_strike");
    assert_eq!(strikes.hits[0].target, near);
    assert!(strikes.hits[0].killed);
    assert_eq!(strikes.enemies.len(), 1);
    assert_eq!(strikes.enemies[0].0, far);
}

#[test]
fn ground_wave_giant_climbs_one_step_and_stops_at_range() {
    let mut app = bro_app(17);
    {
        let mut grid = app.world_mut().resource_mut::<TerrainGrid>();
        grid.cells[1][8..20].fill(2);
        let hp = TerrainHealth::from_grid(&grid);
        app.insert_resource(hp);
    }

    let origin = Vec2::new(96.0, 8.0);
    let left_mook = spawn_mook(&mut app, Vec2::new(origin.x - 40.0, 8.0), 1);
    let step_mook = spawn_mook(&mut app, Vec2::new(origin.x + 40.0, 24.0), 1);
    let far_mook = spawn_mook(&mut app, Vec2::new(origin.x + 100.0, 24.0), 1);
    let wave = {
        let mut cmds = app.world_mut().commands();
        crate::player::bros::ground_wave::spawn_ground_wave(
            &mut cmds,
            crate::player::bros::ground_wave::WaveKind::Giant,
            origin,
            48.0,
            false,
            true,
        )
    };
    app.world_mut().flush();

    run_for(&mut app, 1.0, PlayerInput::default());

    assert!(
        app.world().get_entity(step_mook).is_err(),
        "Giant wave must climb the 1-cell step and kill Mook at +40 px"
    );
    assert!(
        app.world().get_entity(left_mook).is_ok(),
        "Right-only wave must leave Mook at -40 px alive"
    );
    assert!(
        app.world().get_entity(far_mook).is_ok(),
        "Range-48 wave must stop before Mook at +100 px"
    );
    assert!(
        app.world().get_entity(wave).is_err(),
        "Ground wave entity must despawn within 1.0 s"
    );
}

#[test]
fn shock_wave_loses_one_damage_per_hit() {
    let mut app = bro_app(17);
    let m1 = spawn_mook(&mut app, Vec2::new(100.0, 8.0), 8);
    let m2 = spawn_mook(&mut app, Vec2::new(116.0, 8.0), 8);
    let m3 = spawn_mook(&mut app, Vec2::new(132.0, 8.0), 8);

    let pdef = bro_defs::ProjectileDef {
        class: "BulletShockWave",
        sprite: Some("proj/17.rgba"),
        frame_w: 16.0,
        frame_h: 16.0,
        frames: 2,
        draw_w: 24.0,
        draw_h: 24.0,
        damage: 3,
        life: 0.11,
        size: 6.0,
        affect_scenery: true,
        wide: true,
        horizontal: true,
        explode_range: 0.0,
        gravity: 0.0,
        bounce_x: 0.0,
        bounce_y: 0.0,
        friction: 0.0,
        max_penetrations: 3,
    };
    let wave = app
        .world_mut()
        .spawn((
            Bullet {
                vel: Vec2::new(400.0, 0.0),
                life: 0.11,
                anim_time: 0.0,
                def: pdef,
                pierce_left: 3,
                hit_cooldown: 0.0,
            },
            ShockWaveState {
                full_life: 0.11,
                last_pierce: 3,
            },
            Sprite::default(),
            Transform::from_xyz(80.0, 18.0, Z_BULLET),
        ))
        .id();

    run_for(&mut app, 0.20, PlayerInput::default());

    let hp1 = app
        .world()
        .get::<crate::doodads::MookExtra>(m1)
        .expect("m1 alive")
        .hp;
    let hp2 = app
        .world()
        .get::<crate::doodads::MookExtra>(m2)
        .expect("m2 alive")
        .hp;
    let hp3 = app
        .world()
        .get::<crate::doodads::MookExtra>(m3)
        .expect("m3 alive")
        .hp;
    assert_eq!((hp1, hp2, hp3), (5, 6, 7));
    assert!(
        app.world().get_entity(wave).is_err(),
        "ShockWave must despawn after 3 penetrations"
    );
}

#[test]
fn electric_zap_expires_after_max_life() {
    let mut app = bro_app(30);
    let zap = {
        let mut cmds = app.world_mut().commands();
        crate::player::bros::electric_zap::spawn_zap(
            &mut cmds,
            Vec2::new(48.0, 20.0),
            Vec2::new(120.0, 24.0),
            crate::player::bros::electric_zap::ZapStyle {
                reposition: (0.04, 0.07),
            },
            42,
        )
    };
    app.world_mut().flush();

    run_for(&mut app, 0.10, PlayerInput::default());
    assert!(
        app.world().get_entity(zap).is_ok(),
        "ElectricZap must still exist after 0.10 s"
    );

    run_for(&mut app, 0.10, PlayerInput::default());
    assert!(
        app.world().get_entity(zap).is_err(),
        "ElectricZap must expire after 0.20 s (> MaxLife 0.15 s)"
    );
}

#[test]
fn bronan_three_charge_levels_give_three_wave_speeds() {
    let fire_in = PlayerInput {
        fire_held: true,
        fire_just_pressed: true,
        ..Default::default()
    };
    let expected = [(0.1_f32, 83.3_f32), (1.0, 166.7), (2.4, 250.0)];
    for (hold_secs, want_speed) in expected {
        let mut app = bro_app(17);
        run_for(&mut app, hold_secs, fire_in);
        let mut wave: Option<(f32, i32)> = None;
        for _ in 0..8 {
            step_app(&mut app, PlayerInput::default());
            if let Some(b) = app
                .world_mut()
                .query::<&Bullet>()
                .iter(app.world())
                .find(|b| b.def.class == "BulletShockWave")
            {
                wave = Some((b.vel.x.abs(), b.def.damage));
                break;
            }
        }
        let (speed, damage) = wave.unwrap_or_else(|| {
            panic!("expected BulletShockWave after holding Fire {hold_secs}s and releasing")
        });
        assert!(
            (speed - want_speed).abs() <= 1.0,
            "hold {hold_secs}s: expected wave speed ~{want_speed}, got {speed}"
        );
        if hold_secs <= 0.2 {
            assert_eq!(
                damage, 3,
                "hold {hold_secs}s: base BulletShockWave damage must be 3 (BronanTheBrobarian.cs:430)"
            );
        }
    }
}

#[test]
fn bronan_slam_sends_one_giant_wave_forward() {
    use crate::player::bros::ground_wave::{ExplosionGroundWave, WaveKind};
    use std::collections::HashSet;

    let mut app = bro_app(17);
    // Walk right so both -60 px and +60 px lie over solid floor, then settle.
    run_for(
        &mut app,
        0.7,
        PlayerInput {
            move_x: 1.0,
            ..Default::default()
        },
    );
    run_for(&mut app, 0.2, PlayerInput::default());

    let p = {
        let mut q = app.world_mut().query::<(&Player, &Transform)>();
        let (_, tf) = q.single(app.world()).unwrap();
        tf.translation.truncate() - Vec2::new(0.0, SPRITE_OFFSET_Y)
    };
    let ammo_before = app
        .world_mut()
        .query::<&Player>()
        .single(app.world())
        .unwrap()
        .special_ammo;

    let mook_front = spawn_mook(&mut app, Vec2::new(p.x + 60.0, 8.0), 4);
    let mook_back = spawn_mook(&mut app, Vec2::new(p.x - 60.0, 8.0), 4);

    step_app(
        &mut app,
        PlayerInput {
            special_just_pressed: true,
            ..Default::default()
        },
    );
    let ammo_after_launch = app
        .world_mut()
        .query::<&Player>()
        .single(app.world())
        .unwrap()
        .special_ammo;
    assert_eq!(
        ammo_after_launch, ammo_before,
        "Bronan slam must spend ammo on landing, not launch (BronanTheBrobarian.cs:275)"
    );

    let mut giant_waves: HashSet<Entity> = HashSet::new();
    let mut saw_left_true = false;
    for _ in 0..90 {
        step_app(&mut app, PlayerInput::default());
        let mut wq = app.world_mut().query::<(Entity, &ExplosionGroundWave)>();
        for (e, w) in wq.iter(app.world()) {
            if w.kind == WaveKind::Giant {
                giant_waves.insert(e);
                if w.left_wave {
                    saw_left_true = true;
                }
            }
        }
    }

    let ammo_after = app
        .world_mut()
        .query::<&Player>()
        .single(app.world())
        .unwrap()
        .special_ammo;
    assert_eq!(ammo_after, ammo_before - 1, "slam spends 1 ammo on landing");
    assert_eq!(
        giant_waves.len(),
        1,
        "slam spawns exactly one Giant wave, got {}",
        giant_waves.len()
    );
    assert!(
        !saw_left_true,
        "facing-right Giant wave must have left_wave == false (BronanTheBrobarian.cs:279)"
    );
    assert!(
        app.world().get_entity(mook_front).is_err(),
        "Giant wave must kill Mook at +60 px"
    );
    assert!(
        app.world().get_entity(mook_back).is_ok(),
        "forward-only Giant wave must spare Mook at -60 px"
    );
}

#[test]
fn bronan_uppercut_hits_on_frame_three_and_air_smash_blasts_on_landing() {
    // Part 1: Grounded uppercut — no hit before 0.075 s, kill by 0.20 s.
    let mut app = bro_app(17);
    let p = {
        let mut q = app.world_mut().query::<(&Player, &Transform)>();
        let (_, tf) = q.single(app.world()).unwrap();
        tf.translation.truncate() - Vec2::new(0.0, SPRITE_OFFSET_Y)
    };
    let mook = spawn_mook(&mut app, Vec2::new(p.x + 10.0, 8.0), 4);
    run_for(
        &mut app,
        0.06,
        PlayerInput {
            melee_just_pressed: true,
            ..Default::default()
        },
    );
    let hp_early = app
        .world()
        .get::<crate::doodads::MookExtra>(mook)
        .expect("mook must not be killed before 0.075 s")
        .hp;
    assert_eq!(hp_early, 4, "no uppercut hit before 0.075 s");

    run_for(&mut app, 0.14, PlayerInput::default());
    assert!(
        app.world().get_entity(mook).is_err(),
        "uppercut must kill Mook by 0.20 s (BronanTheBrobarian.cs:496)"
    );

    // Part 2: Airborne meteor smash — two Mooks within 40 px die on landing.
    let mut air = bro_app(17);
    run_for(
        &mut air,
        0.5,
        PlayerInput {
            move_x: 1.0,
            ..Default::default()
        },
    );
    run_for(&mut air, 0.15, PlayerInput::default());
    run_for(
        &mut air,
        0.22,
        PlayerInput {
            jump_held: true,
            jump_just_pressed: true,
            jump_button_just_pressed: true,
            ..Default::default()
        },
    );
    let air_pos = {
        let mut q = air.world_mut().query::<(&Player, &Transform)>();
        let (pl, tf) = q.single(air.world()).unwrap();
        assert!(!pl.grounded, "Bronan must be airborne before air smash");
        tf.translation.truncate() - Vec2::new(0.0, SPRITE_OFFSET_Y)
    };
    let m_left = spawn_mook(&mut air, Vec2::new(air_pos.x - 32.0, 8.0), 6);
    let m_right = spawn_mook(&mut air, Vec2::new(air_pos.x + 32.0, 8.0), 6);

    run_for(
        &mut air,
        0.65,
        PlayerInput {
            melee_just_pressed: true,
            ..Default::default()
        },
    );
    assert!(
        air.world().get_entity(m_left).is_err(),
        "air smash landing blast must kill Mook at -32 px"
    );
    assert!(
        air.world().get_entity(m_right).is_err(),
        "air smash landing blast must kill Mook at +32 px"
    );
}

#[test]
fn broheart_claymore_strikes_once_per_swing_without_projectile() {
    let mut app = bro_app(28);
    let p = {
        let mut q = app.world_mut().query::<(&Player, &Transform)>();
        let (_, tf) = q.single(app.world()).unwrap();
        tf.translation.truncate() - Vec2::new(0.0, SPRITE_OFFSET_Y)
    };
    let mook = spawn_mook(&mut app, Vec2::new(p.x + 20.0, 8.0), 8);

    // One Fire press: windup is frame 6 (0.05 s) + frame 5 (0.125 s) = 0.175 s
    // (`BroveHeart.cs:474-519`), so no hit happens before 0.17 s.
    step_app(
        &mut app,
        PlayerInput {
            fire_held: true,
            fire_just_pressed: true,
            ..Default::default()
        },
    );
    assert!(
        bullets(&mut app).is_empty(),
        "Claymore swing must not spawn a visible bullet (BroveHeart.cs:191)"
    );

    run_for(&mut app, 0.15, PlayerInput::default());
    assert!(
        bullets(&mut app).is_empty(),
        "Claymore swing must produce 0 visible bullets during windup"
    );
    let hp_early = app
        .world()
        .get::<crate::doodads::MookExtra>(mook)
        .expect("Mook must not be hit before 0.17 s (BroveHeart.cs:474-519)")
        .hp;
    assert_eq!(hp_early, 8, "no Claymore hit before 0.17 s");

    // Finish the swing; frame 4 strikes once for enemySwordDamage = 8.
    run_for(&mut app, 0.25, PlayerInput::default());
    assert!(
        bullets(&mut app).is_empty(),
        "Claymore swing must produce 0 visible bullets after striking"
    );
    assert!(
        app.world().get_entity(mook).is_err(),
        "single Claymore swing must kill Mook with hp 8 at +20 px (BroveHeart.cs:214)"
    );
}

#[test]
fn broheart_throws_sword_fights_with_fists_and_picks_it_up() {
    let mut app = bro_app(28);
    // Give distinct handle for extra sheet so we also verify `update_special_buffs`
    // does not clobber `EXTRA_DISARMED` back to `sprites.gun`.
    let mut images = Assets::<Image>::default();
    let disarmed_handle: Handle<Image> = images.add(crate::assets::rgba_to_image(
        2,
        2,
        [255, 255, 255, 255].repeat(4),
        false,
    ));
    app.world_mut().resource_mut::<PlayerSprites>().extra[0] = disarmed_handle.clone();

    // Press Melee to throw the Claymore (`BroveHeart.cs:699-777`).
    let mut spawned_speed: Option<f32> = None;
    for i in 0..16 {
        step_app(
            &mut app,
            PlayerInput {
                melee_just_pressed: i == 0,
                ..Default::default()
            },
        );
        if spawned_speed.is_none() {
            let swords: Vec<_> = app
                .world_mut()
                .query::<&BroveheartSword>()
                .iter(app.world())
                .collect();
            if !swords.is_empty() {
                assert_eq!(
                    swords.len(),
                    1,
                    "melee must spawn exactly one BroveheartSword"
                );
                spawned_speed = Some(swords[0].vel.x.abs());
            }
        }
    }
    let speed = spawned_speed.expect("melee must spawn a BroveheartSword at FL4");
    assert!(
        (speed - 270.0).abs() <= 1.0,
        "thrown BroveheartSword speed must be 270 px/s, got {speed} (BroveHeart.cs:772)"
    );

    // Finish throw animation and let sword land/stick on the floor.
    run_for(&mut app, 0.55, PlayerInput::default());
    assert!(
        app.world()
            .resource::<ActiveSpecialBuffs>()
            .broheart
            .disarmed,
        "Broheart must be disarmed after FL6 (BroveHeart.cs:779-782)"
    );
    let gun_img = app
        .world_mut()
        .query_filtered::<&Sprite, With<GunVisual>>()
        .single(app.world())
        .unwrap()
        .image
        .clone();
    assert_eq!(
        gun_img, disarmed_handle,
        "update_special_buffs must preserve EXTRA_DISARMED gun sheet while disarmed"
    );

    // Punch a Mook with hp 10 while disarmed: deals 2 or 5 damage, NOT 8 (`BroveHeart.cs:229, 244`).
    let p = {
        let mut q = app.world_mut().query::<(&Player, &Transform)>();
        let (_, tf) = q.single(app.world()).unwrap();
        tf.translation.truncate() - Vec2::new(0.0, SPRITE_OFFSET_Y)
    };
    let mook = spawn_mook(&mut app, Vec2::new(p.x + 12.0, 8.0), 10);
    step_app(
        &mut app,
        PlayerInput {
            fire_held: true,
            fire_just_pressed: true,
            ..Default::default()
        },
    );
    run_for(&mut app, 0.30, PlayerInput::default());
    let hp_after = app
        .world()
        .get::<crate::doodads::MookExtra>(mook)
        .expect("Mook with hp 10 must survive a single disarmed punch")
        .hp;
    let dealt = 10 - hp_after;
    assert!(
        dealt == 2 || dealt == 5,
        "disarmed punch must deal 2 or 5 damage, not 8; dealt {dealt} (BroveHeart.cs:229, 244)"
    );

    // Walk right onto the landed/stuck sword to pick it up (`BroveheartSword.cs:347-387`).
    let sword_x = app
        .world_mut()
        .query::<(&BroveheartSword, &Transform)>()
        .iter(app.world())
        .next()
        .expect("sword must remain in world with no lifetime")
        .1
        .translation
        .x;
    assert!(
        sword_x > p.x,
        "thrown sword should have landed ahead of Broheart"
    );
    run_for(
        &mut app,
        2.0,
        PlayerInput {
            move_x: 1.0,
            ..Default::default()
        },
    );
    assert!(
        !app.world()
            .resource::<ActiveSpecialBuffs>()
            .broheart
            .disarmed,
        "walking onto the landed sword must clear disarmed (BroveHeart.cs:801-808)"
    );
    assert_eq!(
        app.world_mut()
            .query::<&BroveheartSword>()
            .iter(app.world())
            .count(),
        0,
        "picked-up sword must despawn"
    );
}

#[test]
fn disarmed_broheart_punches_with_melee() {
    // `BroveHeart.StartMelee` falls back to the common `meleeType = Punch`.
    let mut app = bro_app(28);
    run_for(&mut app, 0.1, PlayerInput::default());
    step_app(&mut app, press_melee());
    run_for(&mut app, 0.55, PlayerInput::default());
    assert!(buffs(&app).broheart.disarmed);
    let feet = player_state(&mut app).0;
    let mook = spawn_mook(&mut app, feet + Vec2::new(12.0, 0.0), 10);

    step_app(&mut app, press_melee());
    assert!(buffs(&app).punch.active);
    let world = app.world_mut();
    let gun = world
        .query_filtered::<&Visibility, With<GunVisual>>()
        .single(world)
        .unwrap();
    assert_eq!(*gun, Visibility::Hidden, "`AnimatePunch` hides the gun");
    let body = world
        .query_filtered::<&Sprite, With<Player>>()
        .single(world)
        .unwrap();
    assert_eq!(body.rect, Some(frame_rect(25, 8)));

    run_for(&mut app, 0.6, PlayerInput::default());
    assert!(!buffs(&app).punch.active);
    let hp = app
        .world()
        .get::<crate::doodads::MookExtra>(mook)
        .unwrap()
        .hp;
    assert_eq!(hp, 6, "one punch for 4");
}

#[test]
fn broheart_freedom_panics_mooks_for_six_point_seven_seconds() {
    let mut app = bro_app(28);
    let (p, ammo_before) = {
        let mut q = app.world_mut().query::<(&Player, &Transform)>();
        let (pl, tf) = q.single(app.world()).unwrap();
        (
            tf.translation.truncate() - Vec2::new(0.0, SPRITE_OFFSET_Y),
            pl.special_ammo,
        )
    };
    let mook = spawn_mook(&mut app, Vec2::new(p.x + 80.0, 8.0), 4);

    step_app(
        &mut app,
        PlayerInput {
            special_just_pressed: true,
            ..Default::default()
        },
    );
    // Run 3.0 s: AnimateSpecial triggers UseSpecial at FL4, aura grows from 24 to 96 px.
    run_for(&mut app, 3.0, PlayerInput::default());
    let ammo_after = app
        .world_mut()
        .query::<&Player>()
        .single(app.world())
        .unwrap()
        .special_ammo;
    assert_eq!(
        ammo_after,
        ammo_before - 1,
        "FREEDOM must spend 1 special ammo (BroveHeart.cs:678)"
    );
    let panic_at_3s = app
        .world()
        .get::<crate::doodads::MookExtra>(mook)
        .expect("Mook alive")
        .panic;
    assert!(
        panic_at_3s > 0.0,
        "Mook at +80 px must be panicked at 3 s (aura reaches 96 px, BroveHeart.cs:439-449)"
    );
    assert!(
        app.world()
            .resource::<ActiveSpecialBuffs>()
            .broheart
            .freedom_time
            > 0.0,
        "FREEDOM must still be active at 3 s"
    );

    // Run 4.0 s more (6.85 s after activation > 6.7 s): freedom_time must be 0.
    run_for(&mut app, 4.0, PlayerInput::default());
    assert_eq!(
        app.world()
            .resource::<ActiveSpecialBuffs>()
            .broheart
            .freedom_time,
        0.0,
        "freedom_time must reach 0 after 6.7 s (BroveHeart.cs:414, 682)"
    );
}

#[test]
fn clear_modes_resets_late_roster_state() {
    use crate::player::bros::bro_caesar::BroCaesarState;
    use crate::player::bros::bro_lee::{AirDash, BroLeeState};
    use crate::player::bros::bro_max::BroMaxState;
    use crate::player::bros::broc_snipes::{AttackDir, BrocCombo, BrocSnipesState, DashState};
    use crate::player::bros::brocketeer::{BrocketeerState, DivePhase};
    use crate::player::bros::brodator::BrodatorState;
    use crate::player::bros::broddock::BroddockState;
    use crate::player::bros::broden::BrodenState;
    use crate::player::bros::brofessional::{BrofessionalState, TeleportPhase};
    use crate::player::bros::broffy::BroffyState;
    use crate::player::bros::broheart::{BroheartState, ThrowStance};
    use crate::player::bros::brolander::BrolanderState;
    use crate::player::bros::bronan::{BronanState, SlamPhase, SmashState};
    use crate::player::bros::broney_ross::BroneyRossState;
    use crate::player::bros::broniversal::BroniversalState;
    use crate::player::bros::bronnar_jensen::{BronnarJensenState, DriveInput};
    use crate::player::bros::burt_brommer::BurtBrommerState;
    use crate::player::bros::cherry::CherryState;
    use crate::player::bros::demolition_bro::DemolitionBroState;
    use crate::player::bros::desperabro::{DesperabroState, MeleeStance};
    use crate::player::bros::dirty_brory::DirtyBroryState;
    use crate::player::bros::double_bro_seven::{DoubleBroSevenState, Gadget};
    use crate::player::bros::lee_broxmas::LeeBroxmasState;
    use crate::player::bros::punch::PunchState;
    use crate::player::bros::ripbro::RipbroState;
    use crate::player::bros::seth_brondle::SethBrondleState;
    use crate::player::bros::tank_bro::{TankBroState, TankInput};
    use crate::player::bros::the_brode::{PalmPhase, TheBrodeState};
    use crate::player::bros::time_bro::TimeBroState;
    use crate::player::bros::toll_broad::TollBroadState;
    use crate::player::bros::van_damme_kick::{KickKind, VanDammeKickState};
    use crate::player::bros::xebro::XebroState;

    let mut buffs = ActiveSpecialBuffs {
        bronan: BronanState {
            charging: true,
            hold_time: 2.5,
            gun_frame: 9,
            gun_counter: 0.02,
            has_shown_max_charge: true,
            release_hop_pending: true,
            deflect_energy: 0.3,
            slam: SlamPhase::ReadyForBlast,
            slam_frame: 2,
            slam_counter: 0.01,
            slam_facing: -1.0,
            stamp_delay: 0.4,
            smash: SmashState {
                active: true,
                smashing: true,
                frame: 4,
                counter: -0.2,
                hit: true,
                followup: true,
                blasted: true,
                target_x: Some(120.0),
            },
        },
        broheart: BroheartState {
            gun_frame: 4,
            gun_counter: 0.03,
            disarmed: true,
            throw_frame: 3,
            throw_counter: 0.01,
            freedom_time: 4.5,
            aura_radius: 72.0,
            aura_tick: 0.04,
            throwing_sword: true,
            throw_stance: ThrowStance::Dashing,
            sword_spawned: true,
            has_started_firing: true,
            has_hit_with_slice: true,
            has_hit_with_wall: true,
            has_played_attack_hit_sound: true,
            deflect_energy: 0.3,
            deflect_counter: 0.2,
        },
        brolander: BrolanderState {
            gun_frame: 5,
            gun_counter: 0.02,
            kills: 12,
            zapping: true,
            zap_frame: 8,
            zap_counter: 0.01,
            zaps: 9,
            zap_angle: 0.7,
            resurrect_timer: 1.4,
            punch_charge: 2.0,
            ammo: 2,
            resurrecting: true,
            deflect_energy: 0.3,
            deflect_counter: 0.1,
            has_hit_with_slice: true,
            has_hit_with_wall: true,
            level_up_zap_time: 0.5,
            level_up_zap_counter: 0.1,
            level_up_zap_count: 3,
            leveled_up_counter: 0.03,
            leveled_up_trail_count: 7,
            last_zapped: Some(Entity::PLACEHOLDER),
        },
        xebro: XebroState {
            gun_frame: 6,
            gun_counter: 0.02,
            flipping: true,
            flip_frame: 12,
            flip_counter: 0.01,
            chakram_out: true,
            chakram_caught: true,
            flip_melee: true,
            has_flipped: true,
            flip_press_window: 0.15,
            has_hit_with_slice: true,
            has_hit_with_wall: true,
            has_played_attack_hit_sound: true,
            was_grounded: true,
            prev_vel_y: 120.0,
            flip_speed_mult: 1.33,
        },
        broc_snipes: BrocSnipesState {
            combo: BrocCombo {
                attack: Some(AttackDir::Up),
                attack_frame: 3,
                attack_counter: 0.02,
                has_attacked: [true, true, true],
                queued: true,
                gun_frame: 4,
                gun_counter: 0.01,
                x_extra: 90.0,
                sprite_row: 6,
                pause: 0.1,
                dash: DashState {
                    active: true,
                    time: 0.3,
                    tick: 0.02,
                    lock_y: 48.0,
                    target: Some(Entity::PLACEHOLDER),
                    cooldown: 0.4,
                    flip_frame: Some(7),
                },
                attack_has_hit: true,
                has_hit_with_slice: true,
                has_hit_with_wall: true,
                has_played_attack_hit_sound: true,
                deflect_energy: 0.3,
                deflect_counter: 0.2,
                was_grounded: true,
                prev_vel_y: 120.0,
                flip_counter: 0.01,
                dash_frame: 5,
                dash_frame_counter: 0.01,
            },
        },
        the_brode: TheBrodeState {
            combo: BrocCombo {
                attack: Some(AttackDir::Forward),
                attack_frame: 3,
                attack_counter: 0.01,
                has_attacked: [true, false, true],
                queued: true,
                gun_frame: 3,
                gun_counter: 0.01,
                x_extra: 90.0,
                ..Default::default()
            },
            palm: PalmPhase::Lunge,
            palm_frame: 3,
            palm_counter: 0.02,
            palm_tries: 7,
            special_delay: 1.2,
            knife_frame: Some(2),
            knife_counter: 0.01,
            palm_check_pending: true,
            knife_thrown: true,
            knife_followup: true,
        },
        bro_lee: BroLeeState {
            combo: BrocCombo {
                attack: Some(AttackDir::Forward),
                attack_frame: 2,
                attack_counter: 0.02,
                has_attacked: [true, true, true],
                queued: true,
                gun_frame: 11,
                gun_counter: 0.01,
                x_extra: 200.0,
                sprite_row: 1,
                pause: 0.2,
                ..Default::default()
            },
            chain_left: 12,
            chain_target: Some(Vec2::new(100.0, 20.0)),
            airdash: AirDash {
                dir: Some(AttackDir::Forward),
                left: true,
                time: 0.2,
                delay: 0.05,
                used: [true, true, true, true],
            },
            special_active: true,
            has_hit_this_attack: true,
            special_vel: Vec2::new(60.0, -250.0),
            chain_boost: Vec2::new(128.0, 0.0),
            last_free_pos: Vec2::new(48.0, 8.0),
            fader_trail_delay: 0.02,
            elapsed: 3.5,
            last_kiai_time: 3.4,
            prev_vel_x: 80.0,
        },
        broden: BrodenState {
            shocks: 3,
            shock_counter: 0.05,
            dash_time: 0.35,
            dash_tick: 0.02,
            dash_y: 24.0,
            dash_cooldown: 0.4,
            dash_target: Some(Entity::PLACEHOLDER),
            spin_frame: Some(4),
            uppercut_frame: Some(5),
            uppercut_counter: 0.01,
            teleport_frame: Some(10),
            teleport_to: Vec2::new(112.0, 8.0),
            last_down_press: 0.12,
            has_electrified_unit: true,
            dash_elapsed: 0.25,
            spin_counter: 0.01,
            spin_up_time: 0.08,
            uppercut_hit: true,
            uppercut_played_sound: true,
            uppercut_followup: true,
            uppercut_last_try_frame: 5,
            teleport_counter: 0.02,
            was_down: true,
            prev_vel_x: 90.0,
            prev_vel_y: 120.0,
            idle_spark_counter: 0.3,
            shock_bullet_clear: Some(Vec2::new(80.0, 20.0)),
        },
        ripbro: RipbroState {
            special_frame: Some(4),
            special_counter: 0.02,
            ammo_delay: 0.15,
        },
        time_bro: TimeBroState {
            burst_left: 4,
            burst_timer: 0.02,
            fire_delay: 0.3,
            boost_time: 1.8,
            shot_count: 11,
        },
        broniversal: BroniversalState {
            burst_left: 2,
            burst_timer: 0.04,
            fire_delay: 0.25,
            serum_time: 4.2,
            revive_tick: 0.05,
            death_grace: 0.33,
            self_revive_used: true,
            frenzy_kills: 5,
            in_death_grace: true,
            grace_expired: true,
            serum_fx_tick: 0.1,
            firing_inputs: vec![true, false, true],
            pending_serum_revive: Some(Vec2::new(64.0, 8.0)),
        },
        broddock: BroddockState {
            cooking: true,
            cook_time: 1.1,
            rumbled: true,
            fire_delay: 0.25,
            gun_frame: 5,
            gun_counter: 0.02,
            special_frame: Some(3),
            special_counter: 0.01,
            flip_frame: Some(7),
            flip_counter: 0.01,
        },
        cherry: CherryState {
            aim: Vec2::new(-160.0, -330.0),
            fire_counter: 0.05,
            fire_delay: 0.1,
            gun_frame: 3,
            gun_counter: 0.02,
            hover_sin: 1.2,
            boost_time: 0.8,
            flip_frame: Some(4),
            flip_counter: 0.02,
            kick_frame: Some(9),
            kick_counter: 0.01,
            kick_hit: true,
            kick_jumping: true,
            kick_facing: -1.0,
            kick_target_x: Some(80.0),
            kick_followup: true,
            kick_played_miss: true,
            was_grounded: true,
            prev_vel_x: 110.0,
            prev_facing: -1.0,
            holding_down_ground: true,
            was_down: false,
        },
        van_damme_kick: VanDammeKickState {
            active: true,
            frame: 5,
            counter: 0.01,
            kind: KickKind::Split,
            hit: true,
            follow_up: true,
            jumping: true,
            dashing: true,
            rising: true,
            has_jumped: true,
            target_x: Some(96.0),
            played_miss: true,
        },
        bro_max: BroMaxState {
            shotgun: TollBroadState {
                fire_delay: 0.35,
                gun_frame: 5,
                gun_counter: 0.02,
                bullet_clear: Some([Vec2::new(65.0, 26.0), Vec2::new(79.0, 26.0)]),
            },
            throw_frame: Some(3),
            throw_counter: 0.01,
            grab_frame: Some(2),
            grab_counter: 0.02,
            caught: true,
        },
        toll_broad: TollBroadState {
            fire_delay: 0.35,
            gun_frame: 5,
            gun_counter: 0.02,
            bullet_clear: Some([Vec2::new(65.0, 26.0), Vec2::new(79.0, 26.0)]),
        },
        dirty_brory: DirtyBroryState {
            rounds: 2,
            fire_delay: 0.75,
            reload_delay: 0.9,
            reload_stage: 2,
            gun_frame: 11,
            gun_counter: 0.02,
        },
        demolition_bro: DemolitionBroState {
            bomb: Some(Entity::PLACEHOLDER),
            detonate: true,
            fire_delay: 0.45,
            gun_frame: 3,
            gun_counter: 0.02,
            flip_frame: Some(5),
            flip_counter: 0.01,
        },
        broffy: BroffyState {
            gun_frame: 5,
            gun_counter: 0.02,
            melee_frame: Some(4),
            melee_counter: 0.01,
            dashing: true,
            airborne: true,
            melee_hit: true,
            blessed: 1.5,
            revive_delay: 0.4,
            halo_time: 0.3,
            melee_target_x: Some(80.0),
            reviving: true,
            halo_entity: Some(Entity::PLACEHOLDER),
            melee_followup: true,
            fire_count: 3,
        },
        desperabro: DesperabroState {
            hand: -1,
            hand_reset: 0.12,
            fire_delay: 0.3,
            serenade_time: 1.5,
            dance_tick: 0.02,
            guitar_frame: 14,
            idle_time: 2.0,
            rolling_frames: 9,
            roll_counter: 0.01,
            dash_cooldown: 0.4,
            gunfight_time: 1.2,
            serenading: true,
            guitar_counter: 0.02,
            slide_extra_speed: 45.0,
            dashing: true,
            was_dashing: true,
            last_tap_dir: 1,
            tap_timer: 0.1,
            was_move_x: 1,
            was_grounded: true,
            prev_vel_y: -220.0,
            roll_deflect_pos: Some((Vec2::new(54.0, 14.0), 1.0)),
            melee_active: true,
            melee_frame: 3,
            melee_counter: 0.01,
            melee_hit: true,
            melee_followup: true,
            melee_stance: MeleeStance::Dashing,
            gun_frame: 2,
            gun_counter: 0.01,
            finish_serenade_cooldown: 0.6,
            last_attack_cooldown: 0.8,
            idle_guitar_playing: true,
            idle_guitar_elapsed: 1.3,
            idle_frame_accum: 0.03,
            idle_frames: 9,
            ended_serenade_this_frame: true,
            pending_band_spawn: Some((Vec2::new(48.0, 8.0), true)),
            pending_serenade_end: Some(Vec2::new(48.0, 8.0)),
            pending_death_band_fight: true,
            death_band_triggered: true,
            pending_dance_pulse: Some((Vec2::new(48.0, 8.0), Vec2::new(200.0, 64.0), 0.2)),
        },
        broney_ross: BroneyRossState {
            rear_hand: true,
            gun_frame: 6,
            gun_counter: 0.02,
            special_frame: Some(3),
            special_counter: 0.01,
            thrown: 2,
        },
        lee_broxmas: LeeBroxmasState {
            fire_count: 5,
            fire_delay: 0.42,
            gun_frame: 7,
            gun_counter: 0.02,
            spray_frame: Some(2),
            spray_counter: 0.01,
            passes_left: 3,
            spray_count: 4,
        },
        bronnar_jensen: BronnarJensenState {
            car: Some(Entity::PLACEHOLDER),
            drive: DriveInput {
                left: false,
                right: true,
                jump: true,
            },
            car_age: 1.2,
            explode: true,
            lock_time: 0.25,
            special_frame: Some(3),
            special_counter: 0.02,
            fire_delay: 0.4,
            gun_frame: 3,
            gun_counter: 0.01,
        },
        bro_caesar: BroCaesarState {
            wind_up: 0.2,
            fire_counter: 0.02,
            spin: 5,
            spin_counter: 0.01,
            recoil: 6.0,
            wind_down: 1.2,
            gun_frame: 3,
            gun_counter: 0.01,
            slam: SlamPhase::ReadyForBlast,
            slam_frame: 2,
            slam_counter: 0.02,
            stamp_delay: 0.4,
            burst_time: 0.3,
            x_blast: -80.0,
            applied_x_blast: -80.0,
        },
        brodator: BrodatorState {
            charge_time: 0.55,
            holding: true,
            fire_delay: 0.3,
            throw_time: 0.05,
            stealth_time: 3.5,
            pulse_timer: 1.1,
            scanning: true,
            found_target: true,
            glitch_timer: 0.02,
            glitch_frame: 5,
            beeps: 4,
            beep_timer: 0.25,
            beep_interval: 0.4,
            self_destructed: true,
            forget_mooks_pending: true,
            attract_mooks_pending: true,
            spawn_symbol_pending: Some(3),
            start_scan_pending: true,
            was_dead_fire: true,
        },
        brocketeer: BrocketeerState {
            hover_time: 1.8,
            hover_sin: 12.0,
            thrust_dir: Vec2::new(160.0, -330.0),
            thrust_tick: 0.02,
            flame_tick: 0.01,
            dive: DivePhase::Dive,
            suspended: 0.25,
            dive_tick: 0.015,
            trail_tick: 0.02,
            stamp_time: 0.4,
            stamp_frame: 2,
            stamp_counter: 0.05,
            flame_count: 5,
            dive_dir: -1.0,
            x_blast: -90.0,
            applied_x_blast: -90.0,
            was_grounded: true,
            was_coyote: true,
            had_jump_buf: true,
        },
        brofessional: BrofessionalState {
            gun_frame: 3,
            gun_counter: 0.02,
            special_frame: Some(4),
            special_counter: -0.1,
            melee_queued: true,
            teleport: TeleportPhase::Out,
            teleport_frame: 7,
            teleport_counter: 0.01,
            hold_frames: 12,
            target: Some(Entity::PLACEHOLDER),
            dir: -1.0,
            stab_frame: Some(4),
            stab_counter: 0.02,
            stab_hit: true,
            melee_delay: 0.4,
            pressed_up: true,
            pressed_down: true,
        },
        double_bro_seven: DoubleBroSevenState {
            gadget: Gadget::Laser,
            frame: 9,
            counter: 0.02,
            martinis: 3,
            fuel: 0.5,
            laser_angle: 180.0,
            laser_speed: 160.0,
            laser_target: Some(IVec2::new(6, 2)),
            laser_repeat: 4,
            balaclava_time: 3.2,
            removing: true,
            gun_frame: 3,
            gun_counter: 0.01,
            jetpack_activated: true,
            laser_unit_target: Some(Entity::PLACEHOLDER),
            laser_last_hit: Some(Vec2::new(96.0, 24.0)),
            laser_width: 4.0,
            laser_beam_end: Vec2::new(128.0, 24.0),
            laser_sfx_timer: 0.08,
            plume_timer: 0.02,
            teargas_thrown: true,
            forget_mooks_pending: true,
        },
        seth_brondle: SethBrondleState {
            hovering: true,
            hovered: true,
            hover_time: 2.5,
            hover_frame: 4,
            hover_counter: 0.02,
            mouth_time: 0.15,
            bloody: true,
            hanging: true,
            hang_time: 0.3,
            blink_cooldown: 0.08,
            camera_from: Vec2::new(48.0, 8.0),
            camera_lerp: 0.4,
            mouth_frame: 2,
            mouth_counter: 0.01,
            jump_cooldown: 0.04,
            hang_cooldown: 0.1,
            was_grounded: true,
            was_coyote: true,
            was_wall_dir: 1,
            prev_vel_x: 90.0,
            wall_climbed: 6.0,
        },
        punch: PunchState {
            active: true,
            frame: 4,
            counter: 0.02,
            hit: true,
            followup: true,
            jumping: true,
            dashing: true,
            target_x: Some(72.0),
            flame_counter: 0.03,
            jet_blast_x: -60.0,
        },
        tank_bro: TankBroState {
            fire_delay: 0.8,
            gun_frame: 4,
            gun_counter: 0.02,
            smash: SmashState {
                active: true,
                smashing: true,
                frame: 3,
                counter: 0.01,
                hit: true,
                followup: true,
                blasted: true,
                target_x: Some(96.0),
            },
            piloting: Some(Entity::PLACEHOLDER),
            pilot_time: 1.5,
            drive: TankInput {
                move_x: 1.0,
                jump: true,
                fire: true,
                switch_gun: true,
                leave: true,
            },
            eject: Some(130.0),
        },
        burt_brommer: BurtBrommerState {
            fire_delay: 0.25,
            gun_frame: 12,
            gun_counter: 0.01,
            aiming: true,
            aim_time: 2.3,
            special_cooldown: 0.1,
            reticle: Vec2::new(110.0, 20.0),
            reticle_dir: Vec2::X,
            marks: vec![Entity::PLACEHOLDER],
            plant_cooldown: 0.4,
            reticle_entity: Some(Entity::PLACEHOLDER),
            mark_entities: vec![(Entity::PLACEHOLDER, Entity::PLACEHOLDER)],
        },
        ..Default::default()
    };
    buffs.clear_modes();
    assert_eq!(buffs.punch, PunchState::default());
    assert_eq!(buffs.bronan, BronanState::default());
    assert_eq!(buffs.bro_caesar, BroCaesarState::default());
    assert_eq!(buffs.brodator, BrodatorState::default());
    assert_eq!(buffs.brocketeer, BrocketeerState::default());
    assert_eq!(buffs.ripbro, RipbroState::default());
    assert_eq!(buffs.time_bro, TimeBroState::default());
    assert_eq!(buffs.broniversal, BroniversalState::default());
    assert_eq!(buffs.broddock, BroddockState::default());
    assert_eq!(buffs.cherry, CherryState::default());
    assert_eq!(buffs.cherry.aim, Vec2::new(0.0, -370.0));
    assert_eq!(buffs.van_damme_kick, VanDammeKickState::default());
    assert_eq!(buffs.bro_max, BroMaxState::default());
    assert_eq!(buffs.the_brode, TheBrodeState::default());
    assert_eq!(buffs.double_bro_seven, DoubleBroSevenState::default());
    assert_eq!(buffs.broheart, BroheartState::default());
    assert_eq!(buffs.brofessional, BrofessionalState::default());
    assert_eq!(buffs.broden, BrodenState::default());
    assert_eq!(buffs.brolander, BrolanderState::default());
    assert_eq!(buffs.dirty_brory, DirtyBroryState::default());
    assert_eq!(buffs.tank_bro, TankBroState::default());
    assert_eq!(buffs.bro_lee, BroLeeState::default());
    assert_eq!(buffs.xebro, XebroState::default());
    assert_eq!(buffs.demolition_bro, DemolitionBroState::default());
    assert_eq!(buffs.burt_brommer, BurtBrommerState::default());
    assert_eq!(buffs.broffy, BroffyState::default());
    assert_eq!(buffs.desperabro, DesperabroState::default());
    assert_eq!(buffs.broney_ross, BroneyRossState::default());
    assert_eq!(buffs.lee_broxmas, LeeBroxmasState::default());
    assert_eq!(buffs.bronnar_jensen, BronnarJensenState::default());
    assert_eq!(buffs.broc_snipes, BrocSnipesState::default());
    assert_eq!(buffs.toll_broad, TollBroadState::default());
    assert_eq!(buffs.seth_brondle, SethBrondleState::default());
    assert_eq!(buffs.seth_brondle.camera_lerp, 1.0);
}

fn brolander_swing_kill(app: &mut App, pos: Vec2, hp: i32) {
    let mook = spawn_mook(app, Vec2::new(pos.x + 14.0, 8.0), hp);
    let swings = ((hp + 3) / 4).max(1);
    for _ in 0..swings {
        step_app(
            app,
            PlayerInput {
                fire_held: true,
                fire_just_pressed: true,
                ..Default::default()
            },
        );
        run_for(app, 0.28, PlayerInput::default());
    }
    assert!(
        app.world().get_entity(mook).is_err(),
        "Brolander sword swing must kill Mook (hp={hp}) at +14 px"
    );
}

#[test]
fn brolander_starts_empty_and_gains_one_charge_per_five_kills() {
    let mut app = bro_app(31);
    assert_eq!(
        player_ammo(&mut app),
        0,
        "Brolander must start with 0 special ammo (TheBrolander.prefab originalSpecialAmmo=0)"
    );
    let scale0 = crate::player::bros::stat_scale(31, buffs(&app));
    assert!(
        (scale0.0 - 0.85).abs() < 1e-4,
        "at 0 kills speed scale must be 0.85, got {} (TheBrolander.cs:589)",
        scale0.0
    );

    // Also verify switching to id 31 resets ammo to 0 via apply_bro_switch.
    let root = local_assets_dir();
    if root.join("bros/31_body.rgba").exists() && root.join("props/avatar_31.rgba").exists() {
        let mut sw = App::new();
        let mut images = Assets::<Image>::default();
        let def0 = bro_defs::BROS[0];
        let def31 = bro_defs::BROS[31];
        let sprites = PlayerSprites::load(&root, &mut images, &def0);
        let hud = crate::assets::HudSprites::load(&root, &mut images, &def0);
        sw.insert_resource(images);
        sw.insert_resource(sprites);
        sw.insert_resource(hud);
        sw.insert_resource(ActiveBroDef(def0));
        sw.insert_resource(ActiveSpecialBuffs::default());
        sw.insert_resource(PendingBroSwitch(Some(def31), false));
        sw.add_systems(Update, apply_bro_switch);
        let p = sw
            .world_mut()
            .spawn((
                Sprite::default(),
                Transform::from_xyz(48.0, 8.0 + SPRITE_OFFSET_Y, 0.0),
                Player {
                    spawn: Vec2::new(48.0, 8.0),
                    vel: Vec2::ZERO,
                    facing: 1.0,
                    grounded: true,
                    ducking: false,
                    on_ladder: false,
                    wall_dir: 0,
                    action: Action::Idle,
                    frame: 0,
                    frame_counter: 0.0,
                    frame_rate: IDLE_FRAME_RATE,
                    coyote: 0.0,
                    jump_buffer: 0.0,
                    jump_hold: 0.0,
                    fire_counter: 0.0,
                    was_fire: false,
                    gun_frame: 0,
                    gun_counter: 0.0,
                    knife_hand: 0,
                    last_knife_stab_y: 0.0,
                    special_ammo: 6,
                    using_special: false,
                    special_thrown: false,
                },
            ))
            .id();
        sw.update();
        assert_eq!(
            sw.world().get::<Player>(p).unwrap().special_ammo,
            0,
            "switching to Brolander must set special_ammo to 0"
        );
    }

    // Kill 5 Mooks with sword swings; no visible bullet may ever spawn.
    for _ in 0..5 {
        let pos = player_state(&mut app).0;
        let mook = spawn_mook(&mut app, Vec2::new(pos.x + 14.0, 8.0), 4);
        step_app(
            &mut app,
            PlayerInput {
                fire_held: true,
                fire_just_pressed: true,
                ..Default::default()
            },
        );
        assert!(
            bullets(&mut app).is_empty(),
            "Brolander swing must never spawn a visible bullet (TheBrolander.cs:485-544)"
        );
        for _ in 0..18 {
            step_app(&mut app, PlayerInput::default());
            assert!(
                bullets(&mut app).is_empty(),
                "Brolander swing must never spawn a visible bullet during RunGun"
            );
        }
        assert!(
            app.world().get_entity(mook).is_err(),
            "Mook killed by sword"
        );
    }

    assert_eq!(
        player_ammo(&mut app),
        1,
        "5 sword kills must grant 1 Quickening charge (TheBrolander.cs:557-573)"
    );
    let scale5 = crate::player::bros::stat_scale(31, buffs(&app));
    assert!(
        scale5.0 > 0.98,
        "at 5 kills speed scale must exceed 0.98, got {} (TheBrolander.cs:589)",
        scale5.0
    );
}

fn attach_life_system(app: &mut App, lives: u32) {
    app.insert_resource(PlayerLives(lives));
    app.insert_resource(crate::assets::HudSprites {
        avatar: Handle::default(),
        fire_avatar_1: Handle::default(),
        fire_avatar_2: Handle::default(),
        dead_avatar: Handle::default(),
        alt_avatar: None,
        grenade: Handle::default(),
        white: Handle::default(),
        rescue_circle: Handle::default(),
        rescue_plus1: Handle::default(),
        rescue_arrow: Handle::default(),
        lives: vec![Handle::default(); 10],
    });
    app.insert_resource(PendingBroSwitch::default());
    app.insert_resource(crate::cutscene::CutsceneQueue(None));
    app.insert_resource(crate::cutscene::SeenIntros::default());
    app.insert_resource(crate::flow::MissionFail::default());
    app.add_systems(Update, update_player_life.after(update_brodator_targeting));
}

#[test]
fn brolander_resurrects_only_with_two_charges() {
    // 1) Killed with 1 ammo -> loses a life.
    let mut app1 = bro_app(31);
    attach_life_system(&mut app1, 2);
    for _ in 0..5 {
        let pos = player_state(&mut app1).0;
        brolander_swing_kill(&mut app1, pos, 4);
    }
    assert_eq!(player_ammo(&mut app1), 1);
    let pe1 = app1
        .world_mut()
        .query_filtered::<Entity, With<Player>>()
        .single(app1.world())
        .unwrap();
    {
        let mut life = app1.world_mut().get_mut::<PlayerLife>(pe1).unwrap();
        life.dead = true;
        life.timer = 1.8;
        life.hit_applied = false;
    }
    run_for(&mut app1, 0.2, PlayerInput::default());
    assert_eq!(
        app1.world().resource::<PlayerLives>().0,
        1,
        "killed with 1 ammo must deduct a life (TheBrolander.cs:793-801)"
    );

    // 2) Killed with 2 ammo -> resurrects after 2.6 s with 0 ammo and same lives.
    let mut app2 = bro_app(31);
    attach_life_system(&mut app2, 2);
    for _ in 0..10 {
        let pos = player_state(&mut app2).0;
        brolander_swing_kill(&mut app2, pos, 4);
    }
    assert_eq!(player_ammo(&mut app2), 2);
    let pe2 = app2
        .world_mut()
        .query_filtered::<Entity, With<Player>>()
        .single(app2.world())
        .unwrap();
    {
        let mut life = app2.world_mut().get_mut::<PlayerLife>(pe2).unwrap();
        life.dead = true;
        life.timer = 1.8;
        life.hit_applied = false;
    }
    run_for(&mut app2, 2.7, PlayerInput::default());
    assert!(
        !app2.world().get::<PlayerLife>(pe2).unwrap().dead,
        "killed with 2 ammo must stand again after 2.7 s (TheBrolander.cs:200-221)"
    );
    assert_eq!(
        player_ammo(&mut app2),
        0,
        "resurrection clears special ammo to 0"
    );
    assert_eq!(
        app2.world().resource::<PlayerLives>().0,
        2,
        "resurrection must not spend a life (TheBrolander.cs:798-801)"
    );
}

#[test]
fn brolander_quickening_drains_while_held() {
    use crate::player::bros::electric_zap::ElectricZap;
    use std::collections::HashSet;

    let mut app = bro_app(31);
    for _ in 0..10 {
        let pos = player_state(&mut app).0;
        brolander_swing_kill(&mut app, pos, 4);
    }
    assert_eq!(player_ammo(&mut app), 2);

    // Let Brolander settle on the floor before channeling Quickening.
    run_for(&mut app, 0.25, PlayerInput::default());
    let p = player_state(&mut app).0;
    let mook = spawn_mook(&mut app, Vec2::new(p.x + 60.0, 8.0), 5);

    let mut seen_zaps: HashSet<Entity> = HashSet::new();
    let mut pair_ticks = 0u32;
    let mut saw_non_pair = false;

    for i in 0..95 {
        step_app(
            &mut app,
            PlayerInput {
                special_just_pressed: i == 0,
                special_held: true,
                ..Default::default()
            },
        );
        let mut new_this_frame = 0usize;
        for e in app
            .world_mut()
            .query_filtered::<Entity, With<ElectricZap>>()
            .iter(app.world())
        {
            if seen_zaps.insert(e) {
                new_this_frame += 1;
            }
        }
        if new_this_frame > 0 {
            if new_this_frame.is_multiple_of(2) {
                pair_ticks += 1;
            } else {
                saw_non_pair = true;
            }
        }
    }

    assert!(
        pair_ticks >= 3 && !saw_non_pair,
        "Quickening must spawn ElectricZap entities in mirrored pairs (pair_ticks={pair_ticks}, non_pair={saw_non_pair})"
    );
    assert!(
        app.world().get_entity(mook).is_err(),
        "Quickening must kill a Mook at +60 px (TheBrolander.cs:418-444)"
    );
    assert!(
        player_ammo(&mut app) < 2,
        "holding Quickening through 15 zaps must drain ammo (got {})",
        player_ammo(&mut app)
    );

    // Releasing Special ends Quickening within 0.1 s.
    run_for(&mut app, 0.1, PlayerInput::default());
    let pe = app
        .world_mut()
        .query_filtered::<Entity, With<Player>>()
        .single(app.world())
        .unwrap();
    assert!(
        !app.world().get::<Player>(pe).unwrap().using_special,
        "releasing Special must end Quickening within 0.1 s"
    );
}

#[test]
fn xebro_sword_reaches_thirty_two_pixels_without_projectile() {
    let mut app = bro_app(35);
    run_for(&mut app, 0.1, PlayerInput::default());

    let p0 = player_state(&mut app).0;
    let wall_col = ((p0.x + 32.0) / TILE).round() as usize;
    let wall_row = 1usize;
    app.world_mut().resource_mut::<TerrainGrid>().cells[wall_row][wall_col] = 2;
    app.world_mut().resource_mut::<TerrainHealth>().hp[wall_row][wall_col] = 10;

    let mut saw_visible_bullet = false;
    // Frame 0: press Fire to start sword swing (`gunFrame = 8`, step `0.04 s`,
    // `Xebro.cs:135, 499-531`).
    step_app(
        &mut app,
        PlayerInput {
            fire_just_pressed: true,
            fire_held: true,
            ..Default::default()
        },
    );
    saw_visible_bullet |= !bullets(&mut app).is_empty();

    // 8 more frames (~0.133 s after press, still < 0.16 s): no damage yet (`Xebro.cs:528`).
    for _ in 0..8 {
        step_app(&mut app, PlayerInput::default());
        saw_visible_bullet |= !bullets(&mut app).is_empty();
    }
    let hp_early = app.world().resource::<TerrainHealth>().hp[wall_row][wall_col];
    assert_eq!(
        hp_early, 10,
        "sword must deal no wall damage before 0.16 s (Xebro.cs:499-531)"
    );

    // Finish the swing (~0.35 s more): wall at +32 px loses exactly 4 hp
    // (`Xebro.prefab groundSwordDamage = 4`, `Xebro.cs:606-611`).
    for _ in 0..22 {
        step_app(&mut app, PlayerInput::default());
        saw_visible_bullet |= !bullets(&mut app).is_empty();
    }
    let hp_after = app.world().resource::<TerrainHealth>().hp[wall_row][wall_col];
    assert_eq!(
        hp_after, 6,
        "wall cell at +32 px must lose 4 hp on one swing (Xebro.cs:606-611, got hp={hp_after})"
    );
    assert!(
        !saw_visible_bullet,
        "Xebro sword swing must not spawn any visible projectile (Xebro.cs:627)"
    );
}

#[test]
fn xebro_chakram_flies_diagonally_down_and_catch_returns_ammo() {
    let mut app = bro_app(35);
    assert_eq!(
        player_ammo(&mut app),
        1,
        "Xebro starts with 1 Chakram (Xebro.prefab originalSpecialAmmo = 1)"
    );

    // Enclosed wall at col 5 and ceiling at row 2 so the bounced Chakram returns cleanly.
    {
        let mut grid = app.world_mut().resource_mut::<TerrainGrid>();
        for row in &mut grid.cells[1..=2] {
            row[5] = 2;
        }
        grid.cells[2][2..=5].fill(2);
    }

    step_app(
        &mut app,
        PlayerInput {
            special_just_pressed: true,
            ..Default::default()
        },
    );

    let mut first_vel: Option<Vec2> = None;
    let mut saw_zero_ammo = false;
    for _ in 0..25 {
        step_app(&mut app, PlayerInput::default());
        if player_ammo(&mut app) == 0 {
            saw_zero_ammo = true;
        }
        if first_vel.is_none() {
            for (b, _) in bullets(&mut app) {
                if b.def.class == "Chakram" {
                    first_vel = Some(b.vel);
                    break;
                }
            }
        }
    }
    assert!(
        saw_zero_ammo,
        "throwing Chakram must consume ammo from 1 to 0 (Xebro.cs:469)"
    );
    let vel = first_vel.expect("Chakram projectile must spawn on Special");
    assert!(
        vel.x > 0.0 && vel.y < 0.0 && (vel.x.abs() - vel.y.abs()).abs() < 1.0,
        "first Chakram velocity must fly diagonally down-right with equal |vx| and |vy|, got {vel:?} (Xebro.cs:484-485)"
    );

    // Wait for bounce-back and catch (`Chakram.cs:369-384`, `Xebro.cs:492-496`).
    run_for(&mut app, 1.5, PlayerInput::default());
    let still_flying = bullets(&mut app)
        .into_iter()
        .any(|(b, _)| b.def.class == "Chakram");
    assert!(!still_flying, "Chakram must be despawned once caught");
    assert_eq!(
        player_ammo(&mut app),
        1,
        "catching the Chakram must return ammo to 1 (Xebro.cs:494)"
    );
}

#[test]
fn xebro_fire_with_direction_starts_flip_and_melee_flips_while_chakram_is_out() {
    // Part 1: Fire + direction starts the flip attack (`Xebro.cs:161-165, 250-372`).
    let mut app = bro_app(35);
    run_for(&mut app, 0.1, PlayerInput::default());

    let mut saw_flipping = false;
    let mut max_feet_y = 0.0_f32;
    let mut saw_row_10 = false;
    for i in 0..32 {
        step_app(
            &mut app,
            PlayerInput {
                move_x: 1.0,
                fire_just_pressed: i == 0,
                fire_held: i == 0,
                ..Default::default()
            },
        );
        if buffs(&app).xebro.flipping {
            saw_flipping = true;
            let row = {
                let mut q = app.world_mut().query_filtered::<&Sprite, With<Player>>();
                let rect = q.single(app.world()).unwrap().rect.unwrap();
                (rect.min.y / BODY_SIZE).round() as usize
            };
            if row == 10 {
                saw_row_10 = true;
            }
        }
        max_feet_y = max_feet_y.max(player_state(&mut app).0.y);
    }
    assert!(saw_flipping, "Fire + direction must enter flip attack");
    assert!(
        max_feet_y > 20.0,
        "flip attack must lift feet above 20 px (got {max_feet_y:.2})"
    );
    assert!(saw_row_10, "flip attack body cell must use row 10");

    // Part 2: While Chakram is out, melee starts the flip attack (`Xebro.cs:488`).
    let mut app2 = bro_app(35);
    step_app(
        &mut app2,
        PlayerInput {
            special_just_pressed: true,
            ..Default::default()
        },
    );
    run_for(&mut app2, 0.30, PlayerInput::default());
    assert!(
        buffs(&app2).xebro.chakram_out,
        "Chakram must be marked out after throw"
    );

    let mut melee_saw_flipping = false;
    let mut melee_max_y = 0.0_f32;
    let mut melee_saw_row_10 = false;
    for i in 0..32 {
        step_app(
            &mut app2,
            PlayerInput {
                melee_just_pressed: i == 0,
                ..Default::default()
            },
        );
        if buffs(&app2).xebro.flipping {
            melee_saw_flipping = true;
            let row = {
                let mut q = app2.world_mut().query_filtered::<&Sprite, With<Player>>();
                let rect = q.single(app2.world()).unwrap().rect.unwrap();
                (rect.min.y / BODY_SIZE).round() as usize
            };
            if row == 10 {
                melee_saw_row_10 = true;
            }
        }
        melee_max_y = melee_max_y.max(player_state(&mut app2).0.y);
    }
    assert!(
        melee_saw_flipping,
        "melee while Chakram is out must start the flip attack (Xebro.cs:488)"
    );
    assert!(
        melee_max_y > 20.0,
        "melee flip while Chakram is out must lift feet above 20 px (got {melee_max_y:.2})"
    );
    assert!(
        melee_saw_row_10,
        "melee flip while Chakram is out must use row 10"
    );
}

#[test]
fn broc_snipes_each_direction_has_its_own_hit_box() {
    use crate::doodads::MookCorpse;

    fn lift_above_floor(app: &mut App, target_y: f32) -> Vec2 {
        for i in 0..30 {
            step_app(
                app,
                PlayerInput {
                    jump_just_pressed: i == 0,
                    jump_held: true,
                    ..Default::default()
                },
            );
            let p = player_state(app).0;
            if p.y >= target_y {
                return p;
            }
        }
        player_state(app).0
    }

    fn assert_force_close(got: Vec2, want: Vec2, label: &str) {
        let tol_x = (want.x.abs() * 0.05).max(1.0);
        let tol_y = (want.y.abs() * 0.05).max(1.0);
        assert!(
            (got.x - want.x).abs() <= tol_x && (got.y - want.y).abs() <= tol_y,
            "{label}: expected corpse force ~{want:?} (±5%), got {got:?}"
        );
    }

    let mut forces: Vec<Vec2> = Vec::new();

    // 1) Neutral (`BrocSnipes.cs:70-112, 169-179`): hit centre (+10, +6.5), force (420, 360).
    {
        let mut app = bro_app(45);
        app.insert_resource(crate::DoodadSprites::default());
        let p = lift_above_floor(&mut app, 48.0);
        let mook = spawn_mook(&mut app, p + Vec2::new(10.0, 6.5), 1);
        step_app(
            &mut app,
            PlayerInput {
                fire_just_pressed: true,
                fire_held: true,
                ..Default::default()
            },
        );
        assert!(
            app.world().get_entity(mook).is_err(),
            "Neutral slash must kill Mook at (+10, +6.5) (BrocSnipes.cs:76, 169)"
        );
        let corpse = app
            .world_mut()
            .query::<&MookCorpse>()
            .iter(app.world())
            .next()
            .expect("Neutral slash must spawn MookCorpse");
        assert_force_close(corpse.vel, Vec2::new(420.0, 360.0), "Neutral");
        forces.push(corpse.vel);
    }

    // 2) Up (`BrocSnipes.cs:234-255, 350-369`): hit centre (+6, +12), force (80, 1100);
    //    Mook at (+6, -20) survives.
    {
        let mut app = bro_app(45);
        app.insert_resource(crate::DoodadSprites::default());
        let p = lift_above_floor(&mut app, 48.0);
        let victim = spawn_mook(&mut app, p + Vec2::new(6.0, 12.0), 1);
        let survivor = spawn_mook(&mut app, p + Vec2::new(6.0, -20.0), 1);
        run_for(
            &mut app,
            0.35,
            PlayerInput {
                move_y: 1.0,
                fire_just_pressed: true,
                fire_held: true,
                ..Default::default()
            },
        );
        assert!(
            app.world().get_entity(victim).is_err(),
            "Up attack must kill Mook at (+6, +12) (BrocSnipes.cs:238)"
        );
        assert!(
            app.world().get_entity(survivor).is_ok(),
            "Mook with feet at (+6, -20) must survive the Up attack (BrocSnipes.cs:238)"
        );
        let corpse = app
            .world_mut()
            .query::<&MookCorpse>()
            .iter(app.world())
            .next()
            .expect("Up attack must spawn MookCorpse");
        assert_force_close(corpse.vel, Vec2::new(80.0, 1100.0), "Up");
        forces.push(corpse.vel);
    }

    // 3) Down (`BrocSnipes.cs:260-281, 370-383`): hit centre (+6, +4), force (120, 100);
    //    Mook at (+6, +22) survives.
    {
        let mut app = bro_app(45);
        app.insert_resource(crate::DoodadSprites::default());
        let _ = lift_above_floor(&mut app, 48.0);
        step_app(
            &mut app,
            PlayerInput {
                move_y: -1.0,
                fire_just_pressed: true,
                fire_held: true,
                ..Default::default()
            },
        );
        // Advance through windup frames 0..2 so Mooks are placed at the hero's strike-time feet.
        run_for(&mut app, 0.12, PlayerInput::default());
        let p_strike = player_state(&mut app).0;
        let victim = spawn_mook(&mut app, p_strike + Vec2::new(6.0, 4.0), 1);
        let survivor = spawn_mook(&mut app, p_strike + Vec2::new(6.0, 22.0), 1);
        run_for(&mut app, 0.25, PlayerInput::default());
        assert!(
            app.world().get_entity(victim).is_err(),
            "Down attack must kill Mook at (+6, +4) (BrocSnipes.cs:265)"
        );
        assert!(
            app.world().get_entity(survivor).is_ok(),
            "Mook with feet at (+6, +22) must survive the Down attack (BrocSnipes.cs:265)"
        );
        let corpse = app
            .world_mut()
            .query::<&MookCorpse>()
            .iter(app.world())
            .next()
            .expect("Down attack must spawn MookCorpse");
        assert_force_close(corpse.vel, Vec2::new(120.0, 100.0), "Down");
        forces.push(corpse.vel);
    }

    // 4) Forward (`BrocSnipes.cs:209-230, 384-420`): hit centre (+7, +7), force (420, 160).
    {
        let mut app = bro_app(45);
        app.insert_resource(crate::DoodadSprites::default());
        let _ = lift_above_floor(&mut app, 48.0);
        step_app(
            &mut app,
            PlayerInput {
                move_x: 1.0,
                fire_just_pressed: true,
                fire_held: true,
                ..Default::default()
            },
        );
        run_for(&mut app, 0.12, PlayerInput::default());
        let p_strike = player_state(&mut app).0;
        let victim = spawn_mook(&mut app, p_strike + Vec2::new(7.0, 7.0), 1);
        run_for(&mut app, 0.25, PlayerInput::default());
        assert!(
            app.world().get_entity(victim).is_err(),
            "Forward attack must kill Mook at (+7, +7) (BrocSnipes.cs:212)"
        );
        let corpse = app
            .world_mut()
            .query::<&MookCorpse>()
            .iter(app.world())
            .next()
            .expect("Forward attack must spawn MookCorpse");
        assert_force_close(corpse.vel, Vec2::new(420.0, 160.0), "Forward");
        forces.push(corpse.vel);
    }

    for i in 0..forces.len() {
        for j in (i + 1)..forces.len() {
            assert!(
                forces[i].distance(forces[j]) > 10.0,
                "all four directional forces must differ: {:?} vs {:?}",
                forces[i],
                forces[j]
            );
        }
    }
}

#[test]
fn broc_snipes_directional_attack_works_once_until_landing() {
    fn player_vy(app: &mut App) -> f32 {
        app.world_mut()
            .query::<&Player>()
            .single(app.world())
            .unwrap()
            .vel
            .y
    }

    let mut app = bro_app(45);
    // Jump into the air.
    run_for(
        &mut app,
        0.15,
        PlayerInput {
            jump_just_pressed: true,
            jump_held: true,
            ..Default::default()
        },
    );
    assert!(
        !player_state(&mut app).1,
        "hero must be airborne before first Up attack"
    );

    // First Up press in air raises vy to ~240 on strike frame 2 (`BrocSnipes.cs:513`).
    let mut first_peak_vy = f32::NEG_INFINITY;
    for i in 0..16 {
        step_app(
            &mut app,
            PlayerInput {
                move_y: 1.0,
                fire_just_pressed: i == 0,
                fire_held: i == 0,
                ..Default::default()
            },
        );
        first_peak_vy = first_peak_vy.max(player_vy(&mut app));
    }
    assert!(
        first_peak_vy >= 200.0,
        "first Up attack in air must boost vy to ~240, got {first_peak_vy:.1} (BrocSnipes.cs:513)"
    );

    // Finish first Up attack while still airborne (10 frames ~0.50 s total; 0.27 s already elapsed).
    run_for(&mut app, 0.30, PlayerInput::default());
    let vy_before_second = player_vy(&mut app);
    let grounded_mid = player_state(&mut app).1;
    assert!(
        !grounded_mid,
        "hero must still be airborne before second Up press"
    );

    // Second Up press in the same jump must NOT raise vy again (`BrocSnipes.cs:350`).
    let mut prev_vy = vy_before_second;
    for i in 0..16 {
        step_app(
            &mut app,
            PlayerInput {
                move_y: 1.0,
                fire_just_pressed: i == 0,
                fire_held: i == 0,
                ..Default::default()
            },
        );
        let grounded = player_state(&mut app).1;
        let vy = player_vy(&mut app);
        if grounded {
            break;
        }
        assert!(
            vy <= prev_vy + 1.0,
            "second Up press in air must not raise vy (prev={prev_vy:.1}, now={vy:.1})"
        );
        prev_vy = vy;
    }

    // Land on the floor (`StopAirDashing` resets `hasAttackedUpwards`, `BrocSnipes.cs:552-557`).
    for _ in 0..90 {
        step_app(&mut app, PlayerInput::default());
        if player_state(&mut app).1 {
            break;
        }
    }
    assert!(player_state(&mut app).1, "hero must have landed");

    // Jump again and confirm Up attack raises vy once more.
    run_for(
        &mut app,
        0.15,
        PlayerInput {
            jump_just_pressed: true,
            jump_held: true,
            ..Default::default()
        },
    );
    let mut after_land_peak_vy = f32::NEG_INFINITY;
    for i in 0..16 {
        step_app(
            &mut app,
            PlayerInput {
                move_y: 1.0,
                fire_just_pressed: i == 0,
                fire_held: i == 0,
                ..Default::default()
            },
        );
        after_land_peak_vy = after_land_peak_vy.max(player_vy(&mut app));
    }
    assert!(
        after_land_peak_vy >= 200.0,
        "after landing, Up attack must raise vy again (got {after_land_peak_vy:.1})"
    );
}

#[test]
fn broc_snipes_impale_dash_carries_first_mook() {
    let mut app = bro_app(45);
    step_app(&mut app, PlayerInput::default());

    let start_pos = player_state(&mut app).0;
    let start_ammo = player_ammo(&mut app);
    let mook_spawn_x = start_pos.x + 56.0;
    let mook = spawn_mook(&mut app, Vec2::new(mook_spawn_x, start_pos.y), 5);
    step_app(&mut app, PlayerInput::default());

    // Start impale dash (`BrocSnipes.cs:806-822, 428-484`).
    step_app(
        &mut app,
        PlayerInput {
            special_just_pressed: true,
            ..Default::default()
        },
    );
    assert_eq!(
        player_ammo(&mut app),
        start_ammo - 1,
        "impale dash must consume 1 special ammo (BrocSnipes.cs:817)"
    );

    // Mid-dash (0.35 s = 21 frames): Mook has been impaled and carried forward.
    run_for(&mut app, 0.35, PlayerInput::default());
    let carried_x = app
        .world()
        .get::<Transform>(mook)
        .expect("impaled Mook must remain carried until dash ends")
        .translation
        .x;
    assert!(
        carried_x > mook_spawn_x + 12.0,
        "impale dash must carry Mook forward from {mook_spawn_x:.1}, got {carried_x:.1}"
    );

    // Finish the 0.50 s dash (remaining 0.15 s = 9 frames).
    run_for(&mut app, 0.15, PlayerInput::default());
    let end_pos = player_state(&mut app).0;
    let dx = (end_pos.x - start_pos.x).abs();
    let dy = (end_pos.y - start_pos.y).abs();
    assert!(
        (100.0..=130.0).contains(&dx),
        "impale dash must move feet 100..=130 px in 0.5 s, got {dx:.1}"
    );
    assert!(
        dy < 1.0,
        "impale dash must lock Y within 1 px during 0.5 s, got dy={dy:.2}"
    );
    assert!(
        app.world().get_entity(mook).is_err(),
        "impaled Mook must be dead at the end of the dash (BrocSnipes.cs:471)"
    );
}

#[test]
fn the_brode_palm_hit_spends_ammo_and_grants_invulnerability() {
    let mut app = bro_app(24);
    step_app(&mut app, PlayerInput::default());

    let start_pos = player_state(&mut app).0;
    assert_eq!(
        player_ammo(&mut app),
        5,
        "TheBrode starts with 5 special ammo (TheBrode.prefab originalSpecialAmmo = 5)"
    );
    let _mook = spawn_mook(&mut app, Vec2::new(start_pos.x + 20.0, start_pos.y), 5);
    step_app(&mut app, PlayerInput::default());

    step_app(
        &mut app,
        PlayerInput {
            special_just_pressed: true,
            ..Default::default()
        },
    );
    run_for(&mut app, 0.35, PlayerInput::default());

    assert_eq!(
        player_ammo(&mut app),
        4,
        "Five-Point Palm hit must spend 1 special ammo (TheBrode.cs:30)"
    );
    let pe = app
        .world_mut()
        .query_filtered::<Entity, With<Player>>()
        .single(app.world())
        .unwrap();
    let invuln = app.world().get::<PlayerLife>(pe).unwrap().invuln;
    assert!(
        invuln > 1.5,
        "Five-Point Palm hit must grant 2 s invulnerability (> 1.5 s remaining), got {invuln:.2} (TheBrode.cs:31-32)"
    );
}

#[test]
fn the_brode_missed_palm_delays_special_for_one_and_a_half_seconds() {
    let mut app = bro_app(24);
    step_app(&mut app, PlayerInput::default());
    assert_eq!(player_ammo(&mut app), 5);

    // Trigger Five-Point Palm with no target in range.
    step_app(
        &mut app,
        PlayerInput {
            special_just_pressed: true,
            ..Default::default()
        },
    );

    // Wait for the 10-try miss animation to finish (`TheBrode.cs:35-44, 77-97`).
    let pe = app
        .world_mut()
        .query_filtered::<Entity, With<Player>>()
        .single(app.world())
        .unwrap();
    let mut finished = false;
    for _ in 0..50 {
        step_app(&mut app, PlayerInput::default());
        if !app.world().get::<Player>(pe).unwrap().using_special {
            finished = true;
            break;
        }
    }
    assert!(finished, "missed Five-Point Palm must finish by FL7");
    assert_eq!(
        player_ammo(&mut app),
        5,
        "missed Five-Point Palm must not spend ammo (TheBrode.cs:35-44)"
    );

    // 1.0 s after the miss: specialDelay (1.5 s) is still active -> second press does nothing.
    run_for(&mut app, 1.0, PlayerInput::default());
    step_app(
        &mut app,
        PlayerInput {
            special_just_pressed: true,
            ..Default::default()
        },
    );
    assert!(
        !app.world().get::<Player>(pe).unwrap().using_special,
        "special press at 1.0 s after miss must be blocked by 1.5 s specialDelay (TheBrode.cs:42, 119)"
    );

    // 1.6 s after the miss (0.6 s later): specialDelay has expired -> press starts a new palm.
    run_for(&mut app, 0.6, PlayerInput::default());
    step_app(
        &mut app,
        PlayerInput {
            special_just_pressed: true,
            ..Default::default()
        },
    );
    assert!(
        app.world().get::<Player>(pe).unwrap().using_special,
        "special press at 1.6 s after miss must start a new palm (TheBrode.cs:42, 119)"
    );
}

#[test]
fn the_brode_melee_throws_knife() {
    let mut app = bro_app(24);
    step_app(&mut app, PlayerInput::default());

    // `TheBrode.StartCustomMelee` (`TheBrode.cs:201`) sets `counter = -0.05`,
    // `AnimateCustomMelee` (`TheBrode.cs:221-224, 232, 239`) holds FL1 by
    // `-0.0334` at `frameRate = 0.025`, so FL3 throws `ThrowingKnife` at
    // `0.075 + 0.0584 + 0.025 = 0.1584 s` (10 frames at 60 FPS = 0.167 s).
    let mut spawned_at: Option<(f32, f32, i32, f32)> = None;
    let mut knife_count = 0usize;
    for i in 0..18 {
        step_app(
            &mut app,
            PlayerInput {
                melee_just_pressed: i == 0,
                ..Default::default()
            },
        );
        let knives: Vec<_> = bullets(&mut app)
            .into_iter()
            .filter(|(b, _)| b.def.class == "ThrowingKnife")
            .collect();
        if !knives.is_empty() && spawned_at.is_none() {
            let (b, _) = &knives[0];
            spawned_at = Some(((i + 1) as f32 / 60.0, b.vel.x, b.def.damage, b.def.life));
            knife_count = knives.len();
        }
    }

    let (t, vx, dmg, life) =
        spawned_at.expect("TheBrode melee must spawn a ThrowingKnife bullet (TheBrode.cs:239-255)");
    assert_eq!(knife_count, 1, "exactly one ThrowingKnife bullet per melee");
    assert!(
        (0.14..=0.20).contains(&t),
        "ThrowingKnife must spawn at FL3 (~0.167 s with -0.05 start and -0.0334 FL1 hold, TheBrode.cs:201, 221-224, 239), got {t:.3} s"
    );
    assert!(
        (vx - 250.0).abs() < 1.0,
        "ThrowingKnife speed must be 250 px/s (TheBrode.cs:254), got {vx:.1}"
    );
    assert_eq!(
        dmg, 3,
        "ThrowingKnife damage must be 3 (TheBrode.prefab throwingKnife)"
    );
    assert!(
        (life - 0.2).abs() < 1e-3,
        "ThrowingKnife life must be 0.2 s (TheBrode.prefab throwingKnife), got {life}"
    );
}

#[test]
fn bro_lee_hit_pauses_fall_and_resets_directions() {
    let mut app = bro_app(34);

    // Jump high into the air so BroLee stays airborne through the first kick,
    // the 0.2 s hit pause, and the follow-up forward kick.
    run_for(
        &mut app,
        0.22,
        PlayerInput {
            jump_just_pressed: true,
            jump_held: true,
            ..Default::default()
        },
    );
    let (p_air, grounded_air, _) = player_state(&mut app);
    assert!(!grounded_air && p_air.y > 40.0, "hero must be high in air");

    // Place a Mook directly in the path of the Forward air kick (`BroLee.cs:258`).
    let mook = spawn_mook(&mut app, p_air + Vec2::new(24.0, 0.0), 1);

    // Start first Forward air kick (`BroLee.cs:535-563`).
    step_app(
        &mut app,
        PlayerInput {
            move_x: 1.0,
            fire_just_pressed: true,
            fire_held: true,
            ..Default::default()
        },
    );

    // Advance until the Mook is killed on the forward strike frame (FL2..5).
    let mut hit_frame = None;
    for i in 0..16 {
        step_app(&mut app, PlayerInput::default());
        if app.world().get_entity(mook).is_err() {
            hit_frame = Some(i);
            break;
        }
    }
    assert!(
        hit_frame.is_some(),
        "air forward kick must hit and kill the Mook ahead (BroLee.cs:258)"
    );

    // Step one frame so `run_frame` consumes `StrikeHits` and activates `postAttackHitPauseTime = 0.2 s`.
    step_app(&mut app, PlayerInput::default());

    // For 0.18 s after the hit, `vy` must stay 0 and hero must remain airborne
    // (`BroLee.cs:145-151, 271, 276-277`).
    for step in 0..11 {
        let (pl, _) = player_full(&mut app);
        assert!(
            !pl.grounded,
            "hero must stay airborne during hit pause (step={step})"
        );
        assert!(
            pl.vel.y.abs() < 1e-3,
            "hit pause must keep vy == 0 for 0.18 s (BroLee.cs:147, 271, 277), step={step} vy={:.2}",
            pl.vel.y
        );
        step_app(&mut app, PlayerInput::default());
    }

    // Wait for the first Forward kick animation to finish while still airborne.
    for _ in 0..10 {
        step_app(&mut app, PlayerInput::default());
        if buffs(&app).bro_lee.combo.attack.is_none() {
            break;
        }
    }
    assert!(
        !player_state(&mut app).1,
        "hero must still be airborne before second forward kick"
    );

    // Because the hit reset all `has_attacked` flags (`BroLee.cs:266-268`),
    // a second Forward kick must be accepted before landing!
    let x_before_second = player_state(&mut app).0.x;
    step_app(
        &mut app,
        PlayerInput {
            move_x: 1.0,
            fire_just_pressed: true,
            fire_held: true,
            ..Default::default()
        },
    );
    assert_eq!(
        buffs(&app).bro_lee.combo.attack,
        Some(crate::player::bros::broc_snipes::AttackDir::Forward),
        "second forward kick must be accepted in air after hit resets has_attacked (BroLee.cs:266-268)"
    );
    run_for(&mut app, 0.10, PlayerInput::default());
    let x_after_second = player_state(&mut app).0.x;
    assert!(
        x_after_second > x_before_second + 12.0,
        "second forward kick must lunge hero forward (before={x_before_second:.1}, after={x_after_second:.1})"
    );
}

#[test]
fn bro_lee_special_stops_at_fifteen_hits() {
    let mut app = bro_app(34);

    // Expand floor width so 20 Mooks spaced 44 px apart fit cleanly on row 0.
    // Note on spacing: `BroLee.cs:258` uses `Map.HitUnits(..., range: 13f, ..., penetrates: true)`,
    // giving a ±21 px (42 px) horizontal cleave span with Mook half-width 9 (`Map.cs:1597`).
    // 44 px spacing (> 42 px) ensures each of the 15 chain steps (`BroLee.cs:838, 945-996`)
    // hits exactly 1 Mook instead of cleaving multiple Mooks per kick.
    {
        let mut grid = TerrainGrid {
            width: 68,
            height: 9,
            cells: vec![vec![0; 68]; 9],
            back: vec![vec![0; 68]; 9],
            ..default()
        };
        grid.cells[0].fill(2);
        let hp = TerrainHealth::from_grid(&grid);
        app.insert_resource(grid);
        app.insert_resource(hp);
    }

    let start_pos = player_state(&mut app).0;
    let start_ammo = player_ammo(&mut app);
    let mooks: Vec<Entity> = (0..20)
        .map(|i| {
            spawn_mook(
                &mut app,
                Vec2::new(start_pos.x + 24.0 + i as f32 * 44.0, 8.0),
                1,
            )
        })
        .collect();

    // Prime `StrikeHits.enemies` with all 20 Mooks.
    step_app(&mut app, PlayerInput::default());

    // Trigger Dragon Kick special (`BroLee.cs:829-849, 945-1002`).
    step_app(
        &mut app,
        PlayerInput {
            special_just_pressed: true,
            ..Default::default()
        },
    );
    assert_eq!(
        player_ammo(&mut app),
        start_ammo - 1,
        "BroLee special must spend 1 special ammo (BroLee.cs:839)"
    );

    // Run long enough for all 15 chain kicks (~15 * 0.37 s = 5.55 s) to complete.
    run_for(&mut app, 6.5, PlayerInput::default());

    let dead = mooks
        .iter()
        .filter(|&&e| app.world().get_entity(e).is_err())
        .count();
    assert_eq!(
        dead, 15,
        "BroLee special chain must stop at exactly 15 hits (BroLee.cs:838, 947, 995), got {dead} dead"
    );
    assert!(
        !player_full(&mut app).0.using_special,
        "BroLee special must finish after 15 chain steps"
    );
}

#[test]
fn bro_lee_air_dash_is_limited_per_direction_then_falls_back_to_knife() {
    let mut app = bro_app(34);
    run_for(&mut app, 0.05, PlayerInput::default());

    // On the ground, Melee starts the BroBase combat knife (`BroLee.cs:894-897`).
    step_app(
        &mut app,
        PlayerInput {
            move_x: 1.0,
            melee_just_pressed: true,
            ..Default::default()
        },
    );
    assert!(
        buffs(&app).rambro_knife_active,
        "on the ground, Melee must start the combat knife (BroLee.cs:894-897)"
    );
    run_for(&mut app, 0.35, PlayerInput::default());

    // Jump into the air.
    run_for(
        &mut app,
        0.22,
        PlayerInput {
            jump_just_pressed: true,
            jump_held: true,
            ..Default::default()
        },
    );
    assert!(
        !player_state(&mut app).1,
        "hero must be airborne before first forward air dash"
    );

    // First forward Melee press in the air triggers AirDashRight (`BroLee.cs:109-113, 873-879`).
    let x_before_first = player_state(&mut app).0.x;
    let mut saw_delay_cell = false;
    let mut saw_dash_cell = false;
    for i in 0..20 {
        step_app(
            &mut app,
            PlayerInput {
                move_x: if i == 0 { 1.0 } else { 0.0 },
                melee_just_pressed: i == 0,
                ..Default::default()
            },
        );
        let rect = app
            .world_mut()
            .query_filtered::<&Sprite, With<Player>>()
            .single(app.world())
            .unwrap()
            .rect
            .unwrap();
        let col = (rect.min.x / BODY_SIZE).round() as usize;
        let row = (rect.min.y / BODY_SIZE).round() as usize;
        if (col, row) == (18, 5) {
            saw_delay_cell = true;
        }
        if (col, row) == (0, 5) {
            saw_dash_cell = true;
        }
    }
    let x_after_first = player_state(&mut app).0.x;
    assert!(
        saw_delay_cell && saw_dash_cell,
        "forward air dash must show delay cell (18, 5) then dash cell (0, 5) (BroLee.cs:588-595)"
    );
    assert!(
        x_after_first - x_before_first >= 40.0,
        "first forward air dash must move hero strongly right (dx={:.1})",
        x_after_first - x_before_first
    );
    assert!(
        !player_state(&mut app).1,
        "hero must still be airborne before second forward Melee press"
    );

    // Second forward Melee press in the same jump: Right air dash is already used,
    // so it must NOT air-dash again and must fall back to the combat knife!
    let x_before_second = player_state(&mut app).0.x;
    step_app(
        &mut app,
        PlayerInput {
            move_x: 1.0,
            melee_just_pressed: true,
            ..Default::default()
        },
    );
    assert!(
        buffs(&app).bro_lee.airdash.dir.is_none() && buffs(&app).bro_lee.airdash.time == 0.0,
        "second forward press in the same jump must not start another air dash (TestVanDammeAnim.cs:5807)"
    );
    assert!(
        buffs(&app).rambro_knife_active,
        "second forward Melee press with no dash left must fall back to the combat knife (BroLee.cs:894-897)"
    );
    run_for(&mut app, 0.15, PlayerInput::default());
    let x_after_second = player_state(&mut app).0.x;
    assert!(
        (x_after_second - x_before_second) < 30.0,
        "second forward Melee press must not give another air-dash burst (dx={:.1})",
        x_after_second - x_before_second
    );
}

#[test]
fn broden_press_fires_four_branching_shocks() {
    let mut app = bro_app(30);
    let p = {
        let mut q = app.world_mut().query::<(&Player, &Transform)>();
        let (_, tf) = q.single(app.world()).unwrap();
        tf.translation.truncate() - Vec2::new(0.0, SPRITE_OFFSET_Y)
    };
    let m1 = spawn_mook(&mut app, Vec2::new(p.x + 50.0, 8.0), 7);
    let m2 = spawn_mook(&mut app, Vec2::new(p.x + 90.0, 8.0), 3);
    // Settle one frame so `StrikeHits.enemies` contains both Mooks.
    step_app(&mut app, PlayerInput::default());
    let _ = app
        .world_mut()
        .resource_mut::<Messages<Sfx>>()
        .drain()
        .count();

    let mut electric_shocks = 0usize;
    let steps = (0.40_f32 * 60.0).round() as usize;
    for i in 0..steps {
        step_app(
            &mut app,
            PlayerInput {
                fire_held: i == 0,
                fire_just_pressed: i == 0,
                ..Default::default()
            },
        );
        assert!(
            bullets(&mut app).is_empty(),
            "Broden primary shock must not spawn a visible bullet (Broden.cs:441-465)"
        );
        for sfx in app.world_mut().resource_mut::<Messages<Sfx>>().drain() {
            if sfx == Sfx::Electric {
                electric_shocks += 1;
            }
        }
    }

    assert_eq!(
        electric_shocks, 4,
        "single Fire press must fire 4 shocks over 0.4 s (Broden.cs:73-93, maxElectricShocks = 4)"
    );
    assert!(
        app.world().get_entity(m1).is_err(),
        "Mook at +50 px must die from Broden's 4 shocks (Broden.cs:444-450)"
    );
    assert!(
        app.world().get_entity(m2).is_err(),
        "Mook 40 px behind the first (+90 px) must die from branching chain lightning (Broden.cs:449)"
    );
}

#[test]
fn broden_dash_explodes_at_the_end_and_spins_back() {
    let mut app = bro_app(30);
    // Place a 24-HP stone block wall at col 9, row 1 (x = 144, ~96 px ahead of spawn x = 48).
    {
        let mut grid = app.world_mut().resource_mut::<TerrainGrid>();
        grid.cells[1][9] = 8;
        grid.cells[2][9] = 8;
    }
    {
        let mut hp = app.world_mut().resource_mut::<TerrainHealth>();
        hp.hp[1][9] = 24;
        hp.hp[2][9] = 24;
    }
    let ammo_before = player_ammo(&mut app);

    step_app(
        &mut app,
        PlayerInput {
            special_just_pressed: true,
            ..Default::default()
        },
    );

    let mut saw_spin_back_vx = false;
    for _ in 0..42 {
        step_app(&mut app, PlayerInput::default());
        let pl = app
            .world_mut()
            .query_filtered::<&Player, Without<GunVisual>>()
            .single(app.world())
            .unwrap();
        if pl.vel.x < -50.0 {
            saw_spin_back_vx = true;
            break;
        }
    }

    let ammo_after = player_ammo(&mut app);
    assert_eq!(
        ammo_after,
        ammo_before - 1,
        "Broden dash must spend 1 special ammo (Broden.cs:395)"
    );
    let wall_hp = app.world().resource::<TerrainHealth>().hp[1][9];
    let wall_raw = app.world().resource::<TerrainGrid>().cells[1][9];
    assert!(
        wall_raw == 0 || 24 - wall_hp >= 15,
        "dash end must deal 15 ground damage to wall cell (raw={wall_raw}, hp={wall_hp}; Broden.cs:209)"
    );
    assert!(
        saw_spin_back_vx,
        "Broden must spin backward with negative vx after facing-right dash (Broden.cs:168)"
    );
}

#[test]
fn broden_double_down_teleports_behind_the_nearest_mook() {
    let mut app = bro_app(30);
    let p = {
        let mut q = app.world_mut().query::<(&Player, &Transform)>();
        let (_, tf) = q.single(app.world()).unwrap();
        tf.translation.truncate() - Vec2::new(0.0, SPRITE_OFFSET_Y)
    };
    let mook_x = p.x + 60.0;
    let _mook = spawn_mook(&mut app, Vec2::new(mook_x, 8.0), 4);
    step_app(&mut app, PlayerInput::default());

    // Double-tap Down within 0.2 s (`Broden.cs:594-601`).
    run_for(
        &mut app,
        0.033,
        PlayerInput {
            move_y: -1.0,
            ..Default::default()
        },
    );
    run_for(&mut app, 0.033, PlayerInput::default());
    step_app(
        &mut app,
        PlayerInput {
            move_y: -1.0,
            ..Default::default()
        },
    );

    // Midway through teleport (FL ~10 @ 0.025 s), player must be hidden.
    run_for(&mut app, 0.20, PlayerInput::default());
    assert!(
        app.world().resource::<ActiveSpecialBuffs>().hides_player(),
        "hides_player() must be true midway through Broden teleport (Broden.cs:623-626)"
    );

    // Finish teleport (~0.50 s total).
    run_for(&mut app, 0.45, PlayerInput::default());
    assert!(
        !app.world().resource::<ActiveSpecialBuffs>().hides_player(),
        "hides_player() must clear once Broden teleport reaches FL25 (Broden.cs:322-330)"
    );
    let (end_pos, end_facing) = {
        let mut q = app
            .world_mut()
            .query_filtered::<(&Player, &Transform), Without<GunVisual>>();
        let (pl, tf) = q.single(app.world()).unwrap();
        (
            tf.translation.truncate() - Vec2::new(0.0, SPRITE_OFFSET_Y),
            pl.facing,
        )
    };
    assert!(
        end_pos.x > mook_x,
        "Broden must teleport behind Mook at {mook_x}, ended at {:.1} (Broden.cs:245-256)",
        end_pos.x
    );
    assert!(
        end_facing < 0.0,
        "Broden must turn to face Mook after teleporting behind it (facing={end_facing}; Broden.cs:257-259)"
    );

    // Wall safety: solid wall 2 cells thick with no free cell behind it must leave
    // Broden outside solid terrain.
    let mut wall_app = bro_app(30);
    {
        let mut grid = wall_app.world_mut().resource_mut::<TerrainGrid>();
        for row in grid.cells.iter_mut().skip(1) {
            for cell in row.iter_mut().skip(4) {
                *cell = 2;
            }
        }
    }
    step_app(&mut wall_app, PlayerInput::default());
    run_for(
        &mut wall_app,
        0.033,
        PlayerInput {
            move_y: -1.0,
            ..Default::default()
        },
    );
    run_for(&mut wall_app, 0.033, PlayerInput::default());
    step_app(
        &mut wall_app,
        PlayerInput {
            move_y: -1.0,
            ..Default::default()
        },
    );
    run_for(&mut wall_app, 0.65, PlayerInput::default());
    let wall_feet = {
        let mut q = wall_app
            .world_mut()
            .query_filtered::<&Transform, With<Player>>();
        q.single(wall_app.world()).unwrap().translation.truncate() - Vec2::new(0.0, SPRITE_OFFSET_Y)
    };
    let grid = wall_app.world().resource::<TerrainGrid>();
    assert!(
        !crate::terrain::collides_solid_centered(
            grid,
            wall_feet + Vec2::new(0.0, TERRAIN_HALF.y),
            TERRAIN_HALF
        ),
        "Broden teleport against solid wall must leave hero outside solid terrain (feet={wall_feet:?})"
    );
}

#[test]
fn flame_wall_floods_one_side_and_stops_at_solid_cells() {
    let mut app = bro_app(18);
    run_for(&mut app, 0.1, PlayerInput::default());
    let (origin, _, _) = player_state(&mut app);

    // Build a full-height solid wall at column 13 (x = 208).
    {
        let mut grid = app.world_mut().resource_mut::<TerrainGrid>();
        for row in 1..grid.height {
            grid.cells[row][13] = 2;
        }
        let hp = TerrainHealth::from_grid(&grid);
        app.insert_resource(hp);
    }

    let mook_behind_origin = spawn_mook(&mut app, Vec2::new(origin.x - 40.0, 8.0), 1);
    let mook_near_right = spawn_mook(&mut app, Vec2::new(origin.x + 40.0, 8.0), 1);
    let mook_far_right = spawn_mook(&mut app, Vec2::new(origin.x + 120.0, 8.0), 1);
    let mook_behind_wall = spawn_mook(&mut app, Vec2::new(240.0, 8.0), 1);

    // Enemy bullet in the wall's path should be cleared (`damage_shots = true`,
    // `FlameWallExplosion.cs:378`).
    let enemy_shot = app
        .world_mut()
        .spawn((
            crate::doodads::EnemyBullet {
                vel: Vec2::new(-100.0, 0.0),
                life: 2.0,
            },
            Sprite::default(),
            Transform::from_xyz(112.0, 16.0, Z_BULLET),
        ))
        .id();

    // Trigger Ripbro's `RIPBRO_WALL` to the right through real input (`EllenRipbro.cs:72-91`).
    step_app(
        &mut app,
        PlayerInput {
            special_just_pressed: true,
            ..Default::default()
        },
    );
    run_for(&mut app, 1.5, PlayerInput::default());

    assert!(
        app.world()
            .get::<crate::doodads::Mook>(mook_near_right)
            .is_none(),
        "RIPBRO_WALL to the right must kill Mook at +40 px (FlameWallExplosion.cs:374)"
    );
    assert!(
        app.world()
            .get::<crate::doodads::Mook>(mook_far_right)
            .is_none(),
        "RIPBRO_WALL to the right must kill Mook at +120 px (FlameWallExplosion.cs:374)"
    );
    assert!(
        app.world()
            .get::<crate::doodads::Mook>(mook_behind_origin)
            .is_some_and(|m| m.alive),
        "RIPBRO_WALL to the right must spare Mook at -40 px (FlameWallExplosion.cs:127-134)"
    );
    assert!(
        app.world()
            .get::<crate::doodads::Mook>(mook_behind_wall)
            .is_some_and(|m| m.alive),
        "RIPBRO_WALL must stop at a full-height solid wall and spare Mook behind it (FlameWallExplosion.cs:268-306)"
    );
    assert!(
        app.world()
            .get::<crate::doodads::EnemyBullet>(enemy_shot)
            .is_none(),
        "RIPBRO_WALL with damage_shots must destroy enemy bullets in radius 9 (FlameWallExplosion.cs:378)"
    );
}

#[test]
fn ripbro_plasma_leaves_at_seven_hundred() {
    use std::collections::HashSet;

    let mut app = bro_app(18);
    run_for(&mut app, 0.1, PlayerInput::default());
    let (feet, _, _) = player_state(&mut app);

    let mut seen: HashSet<Entity> = HashSet::new();
    let mut fired: Vec<(usize, Bullet, Vec2)> = Vec::new();
    for step in 0..36 {
        step_app(
            &mut app,
            PlayerInput {
                fire_held: true,
                fire_just_pressed: step == 0,
                ..Default::default()
            },
        );
        let mut q = app
            .world_mut()
            .query_filtered::<(Entity, &Bullet, &Transform), Without<StrikeBox>>();
        for (e, b, tf) in q.iter(app.world()) {
            if seen.insert(e) {
                let spawn_pos = tf.translation.truncate() - b.vel * b.anim_time;
                fired.push((step, b.clone(), spawn_pos));
            }
        }
    }

    assert_eq!(
        fired.len(),
        3,
        "holding fire for 0.60 s at 0.2 s cadence must fire 3 PlasmaBullets (EllenRipbro.prefab fireRate=0.2; got {})",
        fired.len()
    );
    for pair in fired.windows(2) {
        let dt_steps = pair[1].0 - pair[0].0;
        assert!(
            (11..=13).contains(&dt_steps),
            "shots must be spaced by ~0.2 s (12 frames @ 60 fps), got {dt_steps} frames"
        );
    }
    for (_, b, spawn_pos) in &fired {
        assert!(
            (b.vel.x - 700.0).abs() < 0.1 && b.vel.y.abs() < 0.1,
            "Ripbro PlasmaBullet velocity must be (700, 0), got {:?} (EllenRipbro.cs:22)",
            b.vel
        );
        assert!(
            ((spawn_pos.x - feet.x) - 12.0).abs() < 0.5
                && ((spawn_pos.y - feet.y) - 7.5).abs() < 0.5,
            "Ripbro muzzle must be at (X + 12*dir, Y + 7.5), got offset {:?} (EllenRipbro.cs:22)",
            *spawn_pos - feet
        );
        assert_eq!(b.def.damage, 2, "PlasmaBullet prefab damage must be 2");
        assert!(
            (b.def.life - 0.18).abs() < 1e-4,
            "PlasmaBullet prefab life must be 0.18"
        );
        assert!(
            (b.def.size - 8.0).abs() < 1e-4,
            "PlasmaBullet prefab size must be 8"
        );
        assert!(
            (b.def.explode_range - 6.0).abs() < 1e-4,
            "PlasmaBullet prefab range must be 6"
        );
    }
}

#[test]
fn ripbro_special_spawns_wall_on_frame_three() {
    let mut app = bro_app(18);
    run_for(&mut app, 0.1, PlayerInput::default());
    assert_eq!(player_ammo(&mut app), 3);

    // 0.08 s after pressing Special: FL < 3 -> no FlameWallExplosion yet.
    run_for(
        &mut app,
        0.08,
        PlayerInput {
            special_just_pressed: true,
            ..Default::default()
        },
    );
    let walls_at_008 = app
        .world_mut()
        .query::<&FlameWallExplosion>()
        .iter(app.world())
        .count();
    assert_eq!(
        walls_at_008, 0,
        "no FlameWallExplosion must exist at 0.08 s before FL3 (EllenRipbro.cs:34)"
    );
    assert_eq!(player_ammo(&mut app), 3);

    // 0.12 s total: FL3 reached -> one wall spawned, ammo still 3 (0.2 s delay).
    run_for(&mut app, 0.04, PlayerInput::default());
    let walls_at_012 = app
        .world_mut()
        .query::<&FlameWallExplosion>()
        .iter(app.world())
        .count();
    assert_eq!(
        walls_at_012, 1,
        "one FlameWallExplosion must exist at 0.12 s on FL3 (EllenRipbro.cs:34, 79)"
    );
    assert_eq!(
        player_ammo(&mut app),
        3,
        "ammo must still be 3 at 0.12 s during 0.2 s delay (EllenRipbro.cs:78, 96-103)"
    );

    // 0.35 s total: 0.2 s delay expired -> ammo decremented to 2.
    run_for(&mut app, 0.23, PlayerInput::default());
    assert_eq!(
        player_ammo(&mut app),
        2,
        "ammo must drop to 2 at 0.35 s after 0.2 s delay (EllenRipbro.cs:96-103)"
    );
    let (p, _) = player_full(&mut app);
    assert!(
        !p.using_special,
        "Ripbro special animation must finish at FL6 (EllenRipbro.cs:38-43)"
    );
}

#[test]
fn toll_broad_third_pellet_keeps_prefab_damage() {
    use std::collections::HashSet;

    let mut app = bro_app(46);
    run_for(&mut app, 0.05, PlayerInput::default());

    let mut seen: HashSet<Entity> = HashSet::new();
    let collect_new = |app: &mut App, seen: &mut HashSet<Entity>| -> Vec<Bullet> {
        let mut q = app
            .world_mut()
            .query_filtered::<(Entity, &Bullet, &Sprite, Option<&Visibility>), Without<StrikeBox>>(
            );
        let mut fresh: Vec<(Entity, Bullet)> = q
            .iter(app.world())
            .filter(|(e, _, sp, vis)| {
                sp.color.alpha() > 0.0
                    && vis.is_none_or(|v| *v != Visibility::Hidden)
                    && seen.insert(*e)
            })
            .map(|(e, b, _, _)| (e, b.clone()))
            .collect();
        fresh.sort_by_key(|(e, _)| e.index());
        fresh.into_iter().map(|(_, b)| b).collect()
    };

    // Single Fire press must immediately spawn 5 visible dragon-breath bullets
    // (`TollBroad.cs:15, 39-48`, `TestVanDammeAnim.cs:6127-6129`).
    step_app(
        &mut app,
        PlayerInput {
            fire_held: true,
            fire_just_pressed: true,
            ..Default::default()
        },
    );
    let shot1 = collect_new(&mut app, &mut seen);
    assert_eq!(
        shot1.len(),
        5,
        "one press must spawn 5 visible bullets (4 flameProjectiles + 1 main, TollBroad.cs:39-48), got {}",
        shot1.len()
    );

    let damages: Vec<i32> = shot1.iter().map(|b| b.def.damage).collect();
    assert_eq!(
        damages,
        vec![3, 5, 1, 5, 5],
        "pellet 3 must keep prefab damage 1 due to double SetDamage(5) on pellet 2 (TollBroad.cs:41-45)"
    );

    let expected_vx = [178.2_f32, 178.2, 168.3, 89.1, 360.0];
    for (i, (b, exp)) in shot1.iter().zip(expected_vx).enumerate() {
        assert!(
            (b.vel.x - exp).abs() <= 0.5,
            "pellet {i} vx must be ~{exp} (±0.5), got {:.2}",
            b.vel.x
        );
    }

    // Repeatedly pressing Fire must not produce the next shot earlier than 0.4 s
    // (`TollBroad.cs:18`: `fireDelay = 0.4f`).
    let mut second_shot_time: Option<f32> = None;
    for step in 1..=36 {
        step_app(
            &mut app,
            PlayerInput {
                fire_held: true,
                fire_just_pressed: true,
                ..Default::default()
            },
        );
        let fresh = collect_new(&mut app, &mut seen);
        if !fresh.is_empty() && second_shot_time.is_none() {
            second_shot_time = Some(step as f32 / 60.0);
            break;
        }
    }
    let next_t =
        second_shot_time.expect("TollBroad must fire a second shot once fireDelay (0.4 s) expires");
    assert!(
        next_t >= 0.4 - 1e-4,
        "next shot must come no earlier than 0.4 s (TollBroad.cs:18), came at {next_t:.3} s"
    );
}

#[test]
fn toll_broad_close_blast_clears_enemy_bullets() {
    let mut app = bro_app(46);
    run_for(&mut app, 0.05, PlayerInput::default());
    let (feet, _, _) = player_state(&mut app);

    let near = app
        .world_mut()
        .spawn((
            crate::doodads::EnemyBullet {
                vel: Vec2::new(-170.0, 0.0),
                life: 1.1,
            },
            Sprite::default(),
            Transform::from_xyz(feet.x + 20.0, feet.y + 10.0, Z_BULLET),
        ))
        .id();
    let far = app
        .world_mut()
        .spawn((
            crate::doodads::EnemyBullet {
                vel: Vec2::new(-170.0, 0.0),
                life: 1.1,
            },
            Sprite::default(),
            Transform::from_xyz(feet.x + 90.0, feet.y + 10.0, Z_BULLET),
        ))
        .id();

    step_app(
        &mut app,
        PlayerInput {
            fire_held: true,
            fire_just_pressed: true,
            ..Default::default()
        },
    );
    step_app(&mut app, PlayerInput::default());

    assert!(
        app.world().get_entity(near).is_err(),
        "EnemyBullet at +20 px must be destroyed by TollBroad close blast (TollBroad.cs:35-36)"
    );
    assert!(
        app.world().get_entity(far).is_ok(),
        "distant EnemyBullet at +90 px must remain untouched"
    );
}

#[test]
fn toll_broad_cluster_throws_three_waves_of_fire() {
    use std::collections::HashSet;

    let mut app = bro_app(46);
    // Keep the thrown cluster grenade inside the test room so it completes all
    // 3 waves instead of sliding off the right edge of the 20-tile flat floor.
    {
        let mut grid = app.world_mut().resource_mut::<TerrainGrid>();
        for row in 1..grid.height {
            grid.cells[row][16] = 2;
        }
        let hp = TerrainHealth::from_grid(&grid);
        app.insert_resource(hp);
    }
    run_for(&mut app, 0.05, PlayerInput::default());

    step_app(
        &mut app,
        PlayerInput {
            special_just_pressed: true,
            ..Default::default()
        },
    );

    let mut seen: HashSet<Entity> = HashSet::new();
    let mut child_spawns: Vec<(f32, &'static str)> = Vec::new();

    for step in 1..=180 {
        step_app(&mut app, PlayerInput::default());
        let t = step as f32 / 60.0;
        let mut q = app
            .world_mut()
            .query_filtered::<(Entity, &Grenade), With<MolotovFire>>();
        for (e, g) in q.iter(app.world()) {
            if seen.insert(e) {
                child_spawns.push((t, g.def.class));
            }
        }
    }

    assert_eq!(
        child_spawns.len(),
        9,
        "TollBroad GrenadeCluster must spawn 9 MolotovFire children across 3 waves (GrenadeCluster.cs:18-41), got {}",
        child_spawns.len()
    );
    assert!(
        child_spawns
            .iter()
            .all(|(_, class)| *class == "GrenadeMolotovFire"),
        "all 9 cluster children must be GrenadeMolotovFire, got {child_spawns:?}"
    );
    let span = child_spawns.last().unwrap().0 - child_spawns.first().unwrap().0;
    assert!(
        (span - 0.4).abs() <= 0.05,
        "first and last wave must be 0.4 s apart (±0.05, waveDelay=0.2 x 2), got {span:.3} s ({child_spawns:?})"
    );
}

#[test]
fn bro_max_fires_dragon_breath() {
    use std::collections::HashSet;

    let mut app = bro_app(23);
    run_for(&mut app, 0.05, PlayerInput::default());

    let mut seen: HashSet<Entity> = HashSet::new();
    let collect_new = |app: &mut App, seen: &mut HashSet<Entity>| -> Vec<Bullet> {
        let mut q = app
            .world_mut()
            .query_filtered::<(Entity, &Bullet, &Sprite, Option<&Visibility>), Without<StrikeBox>>(
            );
        let mut fresh: Vec<(Entity, Bullet)> = q
            .iter(app.world())
            .filter(|(e, _, sp, vis)| {
                sp.color.alpha() > 0.0
                    && vis.is_none_or(|v| *v != Visibility::Hidden)
                    && seen.insert(*e)
            })
            .map(|(e, b, _, _)| (e, b.clone()))
            .collect();
        fresh.sort_by_key(|(e, _)| e.index());
        fresh.into_iter().map(|(_, b)| b).collect()
    };

    // BroMax inherits `TollBroad.UseFire` / `FireWeapon` (`BroMax.cs:3`, `TollBroad.cs:13-50`).
    step_app(
        &mut app,
        PlayerInput {
            fire_held: true,
            fire_just_pressed: true,
            ..Default::default()
        },
    );
    let shot = collect_new(&mut app, &mut seen);
    assert_eq!(
        shot.len(),
        5,
        "BroMax Fire must spawn 5 visible dragon-breath bullets (TollBroad.cs:39-48), got {}",
        shot.len()
    );
    let damages: Vec<i32> = shot.iter().map(|b| b.def.damage).collect();
    assert_eq!(
        damages,
        vec![3, 5, 1, 5, 5],
        "BroMax must share Toll Broad's exact dragon-breath damage list [3, 5, 1, 5, 5] (BroMax.cs:3, TollBroad.cs:39-48)"
    );
}

#[test]
fn bro_max_boomerang_catch_returns_ammo() {
    let mut app = bro_app(23);
    run_for(&mut app, 0.05, PlayerInput::default());

    assert_eq!(
        player_ammo(&mut app),
        3,
        "BroMax starts with 3 special ammo (BroMax prefab originalSpecialAmmo = 3)"
    );

    step_app(
        &mut app,
        PlayerInput {
            special_just_pressed: true,
            ..Default::default()
        },
    );

    let mut saw_thrown_ammo = false;
    let mut saw_positive_vx = false;
    let mut saw_negative_vx = false;
    let mut caught_step: Option<usize> = None;

    // Throw takes ~0.133 s (FL4), outbound 0.75 s, apex hold 2.0 s, return ~0.75 s (~3.65 s total).
    for step in 1..=260 {
        step_app(&mut app, PlayerInput::default());
        let ammo = player_ammo(&mut app);
        let mut active = false;
        for b in app.world_mut().query::<&Bullet>().iter(app.world()) {
            if b.def.class == "Boomerang" {
                active = true;
                if b.vel.x > 10.0 {
                    saw_positive_vx = true;
                }
                if b.vel.x < -10.0 {
                    saw_negative_vx = true;
                }
            }
        }
        if active && ammo == 2 {
            saw_thrown_ammo = true;
        }
        if saw_negative_vx && !active {
            caught_step = Some(step);
            break;
        }
    }

    assert!(
        saw_thrown_ammo,
        "ammo must drop from 3 to 2 when Boomerang spawns (BroMax.cs:19)"
    );
    assert!(
        saw_positive_vx && saw_negative_vx,
        "Boomerang vx must change sign from positive to negative (Boomerang.cs:126-140)"
    );
    assert!(
        caught_step.is_some(),
        "Boomerang must return and be caught by BroMax (Boomerang.cs:425-443)"
    );

    // One tick for `run_frame` to consume `caught` and restore ammo + start grab animation.
    step_app(&mut app, PlayerInput::default());
    assert_eq!(
        player_ammo(&mut app),
        3,
        "catching Boomerang must restore ammo to 3 (BroMax.cs:31-33)"
    );
}

#[test]
fn bro_max_missed_boomerang_drops_behind_the_start() {
    let mut app = bro_app(23);
    // Add an elevated ledge on row 3 (y = 40..56, top 56) above cols 4..=6 (x = 56..104)
    // so BroMax can jump up out of catch range (|dy| >= 14 from Y + 10) while the
    // boomerang flies cleanly underneath at y = 23.
    {
        let mut grid = app.world_mut().resource_mut::<TerrainGrid>();
        grid.cells[3][4..=6].fill(2);
        let hp = TerrainHealth::from_grid(&grid);
        app.insert_resource(hp);
    }
    run_for(&mut app, 0.05, PlayerInput::default());

    // Run right past col 6 so there is room behind the throw for the 48 px drop threshold.
    run_for(
        &mut app,
        0.65,
        PlayerInput {
            move_x: 1.0,
            ..Default::default()
        },
    );
    let (throw_feet, _, _) = player_state(&mut app);

    // Throw boomerang right, then wait for FL7 throw completion.
    step_app(
        &mut app,
        PlayerInput {
            special_just_pressed: true,
            ..Default::default()
        },
    );
    run_for(&mut app, 0.25, PlayerInput::default());
    assert_eq!(player_ammo(&mut app), 2, "ammo must be 2 after throw");

    // Jump straight up clear of the ledge underside, then drift left onto the row-3 ledge.
    step_app(
        &mut app,
        PlayerInput {
            jump_held: true,
            jump_just_pressed: true,
            ..Default::default()
        },
    );
    run_for(
        &mut app,
        0.22,
        PlayerInput {
            jump_held: true,
            ..Default::default()
        },
    );
    run_for(
        &mut app,
        0.45,
        PlayerInput {
            move_x: -1.0,
            ..Default::default()
        },
    );
    let (ledge_feet, _, _) = player_state(&mut app);
    assert!(
        ledge_feet.y >= 55.0,
        "hero must stand on the row-3 ledge (y=56) out of catch range, got y={:.1}",
        ledge_feet.y
    );

    // Wait the remainder of 6.0 s total since throw: boomerang must drop behind
    // start_x - 48, settle on the floor (y = 8 + heightOffGround 5 = 13), and never expire.
    run_for(&mut app, 5.2, PlayerInput::default());

    let mut q = app.world_mut().query::<(&Bullet, &Transform)>();
    let boomerangs: Vec<(Vec2, Vec2)> = q
        .iter(app.world())
        .filter(|(b, _)| b.def.class == "Boomerang")
        .map(|(b, tf)| (tf.translation.truncate(), b.vel))
        .collect();
    assert_eq!(
        boomerangs.len(),
        1,
        "missed Boomerang must never expire and still exist after 6 s (Boomerang.cs:348-350)"
    );
    let (bpos, bvel) = boomerangs[0];
    assert!(
        bpos.x < throw_feet.x + 6.0 - 48.0,
        "Boomerang must drop more than 48 px behind spawn x={:.1}, got x={:.1} (Boomerang.cs:76, 148-158)",
        throw_feet.x + 6.0,
        bpos.x
    );
    assert!(
        (bpos.y - 13.0).abs() <= 2.0 && bvel.length() <= 2.0,
        "Boomerang must rest on the floor (y ≈ 13.0, vel ≈ 0), got pos={bpos:?} vel={bvel:?} (Boomerang.cs:279-307)"
    );
    assert_eq!(
        player_ammo(&mut app),
        2,
        "uncaught Boomerang must not restore ammo"
    );
}

#[test]
fn desperabro_fires_exactly_four_pellets() {
    let mut app = bro_app(40);
    // `Desperabro.cs:246-285` + `Desperabro` prefab (`bulletSpeed = 240`, `damage = 3`, `life = 0.15`):
    // Shot 1 uses hand +1 at `(X + 17*dir, Y + 8)` and sets `fire_delay = 0.05 s`.
    step_app(
        &mut app,
        PlayerInput {
            fire_held: true,
            fire_just_pressed: true,
            ..Default::default()
        },
    );
    let shot1 = bullets(&mut app);
    assert_eq!(
        shot1.len(),
        4,
        "Desperabro primary must fire exactly 4 pellets, got {} (Desperabro.cs:269-272)",
        shot1.len()
    );
    let mut vxs: Vec<f32> = shot1.iter().map(|(b, _)| b.vel.x).collect();
    vxs.sort_by(|a, b| a.total_cmp(b));
    let mut abs_vys: Vec<f32> = shot1.iter().map(|(b, _)| b.vel.y.abs()).collect();
    abs_vys.sort_by(|a, b| a.total_cmp(b));
    for (got, exp) in vxs.iter().zip([240.0_f32, 240.0, 264.0, 264.0]) {
        assert!(
            (*got - exp).abs() < 0.5,
            "expected vx={exp}, got {vxs:?} (Desperabro.cs:269-272, prefab bulletSpeed=240)"
        );
    }
    for (got, exp) in abs_vys.iter().zip([25.0_f32, 25.0, 75.0, 75.0]) {
        assert!(
            (*got - exp).abs() < 0.5,
            "expected |vy|={exp}, got {abs_vys:?} (Desperabro.cs:269-272)"
        );
    }
    assert!(
        shot1.iter().all(|(b, _)| b.def.damage == 3),
        "each BulletDesperabro pellet must deal 3 damage (BulletDesperabro prefab damage=3)"
    );
    let muzzle1_x = shot1
        .iter()
        .find(|(b, _)| (b.vel.x - 240.0).abs() < 0.5)
        .unwrap()
        .1
        .x;

    // Wait 0.067 s (past 0.05 s fire_delay, before 0.2 s hand_reset), then press Fire again.
    run_for(&mut app, 0.067, PlayerInput::default());
    step_app(
        &mut app,
        PlayerInput {
            fire_held: true,
            fire_just_pressed: true,
            ..Default::default()
        },
    );
    let shot2: Vec<_> = bullets(&mut app)
        .into_iter()
        .filter(|(b, _)| b.life > 0.12)
        .collect();
    assert_eq!(
        shot2.len(),
        4,
        "second Desperabro press must fire 4 alternating-hand pellets, got {}",
        shot2.len()
    );
    let muzzle2_x = shot2
        .iter()
        .find(|(b, _)| (b.vel.x - 240.0).abs() < 0.5)
        .unwrap()
        .1
        .x;
    assert!(
        ((muzzle1_x - muzzle2_x).abs() - 12.0).abs() < 0.5,
        "alternating hands must fire from muzzles 12 px apart (muzzle1={muzzle1_x:.2}, muzzle2={muzzle2_x:.2}, Desperabro.cs:268)"
    );
}

#[test]
fn desperabro_serenade_makes_mooks_dance_and_calls_two_bandmates() {
    use crate::player::bros::desperabro::{BandKind, BandMember};

    let mut app = bro_app(40);
    let (p, ammo_before) = {
        let (pl, pos) = player_full(&mut app);
        (pos, pl.special_ammo)
    };
    let mook = spawn_mook(&mut app, Vec2::new(p.x + 150.0, 8.0), 10);

    step_app(
        &mut app,
        PlayerInput {
            special_just_pressed: true,
            ..Default::default()
        },
    );
    run_for(&mut app, 0.2, PlayerInput::default());

    assert_eq!(
        player_ammo(&mut app),
        ammo_before - 1,
        "serenade must spend 1 special ammo (Desperabro.cs:316)"
    );
    let dance = app
        .world()
        .get::<crate::doodads::MookExtra>(mook)
        .expect("Mook alive")
        .dance;
    assert!(
        dance > 0.0,
        "Mook at +150 px must be dancing during serenade, got dance={dance} (Desperabro.cs:170)"
    );
    let mut bq = app.world_mut().query::<&BandMember>();
    let members: Vec<BandKind> = bq.iter(app.world()).map(|m| m.kind).collect();
    assert_eq!(
        members.iter().filter(|&&k| k == BandKind::Campa).count(),
        1,
        "serenade must summon exactly one Campa (Desperabro.cs:605-621)"
    );
    assert_eq!(
        members.iter().filter(|&&k| k == BandKind::Quino).count(),
        1,
        "serenade must summon exactly one Quino (Desperabro.cs:606-622)"
    );

    // Run 4.1 s more (total 4.3 s > 4.2 s): serenade must be finished.
    run_for(&mut app, 4.1, PlayerInput::default());
    assert!(
        !buffs(&app).desperabro.serenading,
        "serenade must finish after 4.2 s (Desperabro.cs:173)"
    );
}

#[test]
fn desperabro_fire_ends_serenade_with_musical_wave() {
    use crate::player::bros::desperabro::BandMember;
    use crate::player::bros::ground_wave::{ExplosionGroundWave, WaveKind};

    let mut app = bro_app(40);
    app.insert_resource(crate::doodads::DoodadSprites::default());
    app.add_systems(
        Update,
        crate::doodads::update_mooks
            .after(update_player)
            .before(update_desperabro_band),
    );
    let p = player_full(&mut app).1;
    let mook = spawn_mook(&mut app, Vec2::new(p.x + 150.0, 8.0), 40);

    step_app(
        &mut app,
        PlayerInput {
            special_just_pressed: true,
            ..Default::default()
        },
    );
    run_for(&mut app, 1.0, PlayerInput::default());
    assert!(
        app.world()
            .get::<crate::doodads::MookExtra>(mook)
            .unwrap()
            .dance
            > 0.0,
        "Mook must be dancing at 1.0 s into serenade"
    );

    // Press Fire at 1.0 s to end serenade early and unleash the Musical ground wave.
    step_app(
        &mut app,
        PlayerInput {
            fire_held: true,
            fire_just_pressed: true,
            ..Default::default()
        },
    );
    assert!(
        !buffs(&app).desperabro.serenading,
        "Fire must end serenade early (Desperabro.cs:248-252)"
    );
    let mut wq = app.world_mut().query::<&ExplosionGroundWave>();
    let musical_waves = wq
        .iter(app.world())
        .filter(|w| w.kind == WaveKind::Musical)
        .count();
    assert_eq!(
        musical_waves, 1,
        "ending serenade must spawn exactly one Musical ground wave (Desperabro.cs:552)"
    );

    // After > 0.2 s, Mook dance timer must decay to 0 and not be renewed.
    run_for(&mut app, 0.35, PlayerInput::default());
    let dance_after = app
        .world()
        .get::<crate::doodads::MookExtra>(mook)
        .expect("Mook still alive")
        .dance;
    assert_eq!(
        dance_after, 0.0,
        "dance must no longer be renewed after serenade ends, got {dance_after}"
    );

    // Switching bro away from Desperabro must despawn all BandMember companions.
    app.world_mut().resource_mut::<ActiveBroDef>().0 = bro_defs::BROS[0];
    step_app(&mut app, PlayerInput::default());
    let remaining = app
        .world_mut()
        .query::<&BandMember>()
        .iter(app.world())
        .count();
    assert_eq!(
        remaining, 0,
        "no BandMember may remain after switching away from Desperabro"
    );
}

#[test]
fn time_bro_press_fires_six_rounds_then_pauses() {
    use std::collections::HashSet;

    // 1. One-frame Fire press fires the full 6-round burst within 0.25 s
    //    (TimeBroVanDamme.cs:37-87).
    let mut app = bro_app(19);
    run_for(&mut app, 0.05, PlayerInput::default());
    let mut seen: HashSet<Entity> = HashSet::new();
    let mut vels: Vec<Vec2> = Vec::new();
    for frame in 0..15 {
        let inp = if frame == 0 {
            PlayerInput {
                fire_held: true,
                fire_just_pressed: true,
                ..Default::default()
            }
        } else {
            PlayerInput::default()
        };
        step_app(&mut app, inp);
        let mut q = app
            .world_mut()
            .query_filtered::<(Entity, &Bullet), Without<StrikeBox>>();
        for (e, b) in q.iter(app.world()) {
            if seen.insert(e) {
                assert_eq!(
                    b.def.damage, 2,
                    "BulletTimeBro prefab damage must be 2 (TimeBroVanDamme prefab)"
                );
                assert!(
                    (b.def.life - 0.333).abs() < 1e-3,
                    "BulletTimeBro prefab life must be 0.333, got {}",
                    b.def.life
                );
                assert!(
                    (b.def.size - 12.0).abs() < 1e-3,
                    "BulletTimeBro prefab size must be 12, got {}",
                    b.def.size
                );
                vels.push(b.vel);
            }
        }
    }
    assert_eq!(
        seen.len(),
        6,
        "one-frame press must fire exactly 6 rounds within 0.25 s (TimeBroVanDamme.cs:62), got {}",
        seen.len()
    );
    let expected_vy = [-15.0_f32, -2.0, 11.0, 15.0, -12.0, 1.0];
    for (i, (&v, &evy)) in vels.iter().zip(expected_vy.iter()).enumerate() {
        assert!(
            (v.x - 320.0).abs() < 1e-3 && (v.y - evy).abs() < 1e-3,
            "round {i} velocity must be (320, {evy}), got {v:?} (TimeBroVanDamme.cs:73)"
        );
    }

    // Extra 0.20 s without Fire must not spawn a 7th bullet.
    for _ in 0..12 {
        step_app(&mut app, PlayerInput::default());
        let mut q = app
            .world_mut()
            .query_filtered::<Entity, (With<Bullet>, Without<StrikeBox>)>();
        for e in q.iter(app.world()) {
            seen.insert(e);
        }
    }
    assert_eq!(
        seen.len(),
        6,
        "releasing Fire after one frame must not fire past 6 rounds, got {}",
        seen.len()
    );

    // 2. Holding Fire continuously pauses at least 0.4 s between the 6th and
    //    7th rounds (TimeBroVanDamme.cs:65).
    let mut app = bro_app(19);
    run_for(&mut app, 0.05, PlayerInput::default());
    let mut seen: HashSet<Entity> = HashSet::new();
    let mut frame_6th: Option<usize> = None;
    let mut frame_7th: Option<usize> = None;
    for frame in 0..50 {
        let inp = PlayerInput {
            fire_held: true,
            fire_just_pressed: frame == 0,
            ..Default::default()
        };
        step_app(&mut app, inp);
        let mut q = app
            .world_mut()
            .query_filtered::<Entity, (With<Bullet>, Without<StrikeBox>)>();
        for e in q.iter(app.world()) {
            if seen.insert(e) {
                if seen.len() == 6 {
                    frame_6th = Some(frame);
                } else if seen.len() == 7 {
                    frame_7th = Some(frame);
                }
            }
        }
    }
    let f6 = frame_6th.expect("6th bullet must spawn while holding Fire");
    let f7 = frame_7th.expect("7th bullet must spawn after 0.4 s pause while holding Fire");
    let gap = (f7 - f6) as f32 / 60.0;
    assert!(
        gap >= 0.4 - 1e-4,
        "7th bullet must fire no earlier than 0.4 s after the 6th (gap={gap:.4}s, f6={f6}, f7={f7}, TimeBroVanDamme.cs:65)"
    );
}

#[test]
fn time_bro_special_slows_mooks_but_not_the_hero() {
    fn run_case(use_special: bool) -> (f32, f32, f32, u8, u8) {
        let mut app = bro_app(19);
        app.insert_resource(crate::doodads::DoodadSprites::default());
        app.add_systems(Update, crate::doodads::update_mooks.after(update_player));
        run_for(&mut app, 0.05, PlayerInput::default());
        let mook = spawn_mook(&mut app, Vec2::new(220.0, 8.0), 10);
        let ammo_before = player_ammo(&mut app);
        let mut peak_slow = 0.0_f32;

        if use_special {
            step_app(
                &mut app,
                PlayerInput {
                    special_just_pressed: true,
                    ..Default::default()
                },
            );
            for _ in 0..16 {
                step_app(&mut app, PlayerInput::default());
                peak_slow = peak_slow.max(app.world().resource::<TimeSlow>().timer);
            }
        } else {
            for _ in 0..17 {
                step_app(&mut app, PlayerInput::default());
            }
        }

        let ammo_after = player_ammo(&mut app);
        let hero_x0 = player_full(&mut app).1.x;
        let mook_x0 = app.world().get::<Transform>(mook).unwrap().translation.x;

        run_for(
            &mut app,
            0.6,
            PlayerInput {
                move_x: 1.0,
                ..Default::default()
            },
        );

        let hero_dx = (player_full(&mut app).1.x - hero_x0).abs();
        let mook_dx = (app.world().get::<Transform>(mook).unwrap().translation.x - mook_x0).abs();
        (peak_slow, hero_dx, mook_dx, ammo_before, ammo_after)
    }

    let (_, hero_dx_normal, mook_dx_normal, _, _) = run_case(false);
    let (peak_slow, hero_dx_slow, mook_dx_slow, ammo_before, ammo_after) = run_case(true);

    assert!(
        (peak_slow - 2.0).abs() < 1e-4,
        "TimeBro special must set TimeSlow.timer to 2.0 (TimeBroVanDamme.cs:138), got {peak_slow}"
    );
    assert_eq!(
        ammo_after,
        ammo_before - 1,
        "TimeBro special must spend 1 ammo (TimeBroVanDamme.cs:136)"
    );
    assert!(
        hero_dx_normal > 20.0 && (hero_dx_slow - hero_dx_normal).abs() <= 2.0,
        "hero must cover the same distance during TimeSlow (normal={hero_dx_normal:.2}, slow={hero_dx_slow:.2}, TimeBroVanDamme.cs:26-35)"
    );
    assert!(
        mook_dx_normal > 5.0 && mook_dx_slow < mook_dx_normal * 0.5,
        "TimeSlow must slow Mooks (normal={mook_dx_normal:.2}, slow={mook_dx_slow:.2})"
    );
}

#[test]
fn van_damme_kick_hits_once_after_frame_four() {
    // 1. Regular Mook (1 hp): no kill before 0.10 s, one kill by 0.20 s
    //    (VanDammeBro.cs:71-74, 148).
    let mut app = bro_app(19);
    run_for(&mut app, 0.05, PlayerInput::default());
    let p = player_full(&mut app).1;
    let mook = spawn_mook(&mut app, Vec2::new(p.x + 12.0, 8.0), 1);

    step_app(
        &mut app,
        PlayerInput {
            melee_just_pressed: true,
            melee_held: true,
            ..Default::default()
        },
    );
    // Total elapsed after 6 frames = 0.10 s: still before FL5.
    for _ in 0..5 {
        step_app(&mut app, PlayerInput::default());
    }
    assert!(
        app.world()
            .get::<crate::doodads::Mook>(mook)
            .is_some_and(|m| m.alive),
        "Van Damme kick must not kill before 0.10 s (FL <= 4, VanDammeBro.cs:71)"
    );

    // 6 more frames (total 0.20 s): FL5 hit must kill the Mook.
    for _ in 0..6 {
        step_app(&mut app, PlayerInput::default());
    }
    assert!(
        app.world().get::<crate::doodads::Mook>(mook).is_none(),
        "Van Damme kick must kill Mook by 0.20 s (VanDammeBro.cs:71-74, 148)"
    );

    // 2. Heavy Mook (10 hp): hit exactly once for 5 damage across the entire kick.
    let mut app = bro_app(19);
    run_for(&mut app, 0.05, PlayerInput::default());
    let p = player_full(&mut app).1;
    let heavy = spawn_mook(&mut app, Vec2::new(p.x + 12.0, 8.0), 10);

    step_app(
        &mut app,
        PlayerInput {
            melee_just_pressed: true,
            melee_held: true,
            ..Default::default()
        },
    );
    run_for(&mut app, 0.35, PlayerInput::default());
    let hp = app
        .world()
        .get::<crate::doodads::MookExtra>(heavy)
        .expect("heavy Mook (10 hp) must survive a single 5-dmg kick")
        .hp;
    assert_eq!(
        hp, 5,
        "Van Damme kick must deal exactly 5 damage once (VanDammeBro.cs:148), remaining hp={hp}"
    );
}

#[test]
fn broniversal_burst_is_three_rounds() {
    use std::collections::HashSet;

    let mut app = bro_app(20);
    run_for(&mut app, 0.05, PlayerInput::default());

    let mut seen: HashSet<Entity> = HashSet::new();
    let mut shots: Vec<(usize, f32)> = Vec::new();
    for frame in 0..45 {
        let inp = PlayerInput {
            fire_held: true,
            fire_just_pressed: frame == 0,
            ..Default::default()
        };
        step_app(&mut app, inp);
        let mut q = app
            .world_mut()
            .query_filtered::<(Entity, &Bullet), Without<StrikeBox>>();
        for (e, b) in q.iter(app.world()) {
            if seen.insert(e) {
                shots.push((frame, b.vel.x));
            }
        }
    }

    assert!(
        shots.len() >= 4,
        "expected at least 4 shots while holding Fire, got {}",
        shots.len()
    );
    for (i, &(_, vx)) in shots.iter().take(3).enumerate() {
        assert!(
            (vx - 420.0).abs() < 1e-3,
            "burst round {} must have vx = 420 (BroniversalSoldier.cs:114, 293), got {vx}",
            i + 1
        );
    }
    let burst_span = (shots[2].0 - shots[0].0) as f32 / 60.0;
    assert!(
        burst_span <= 0.16 + 1e-4,
        "3-round burst must finish within 0.16 s (BroniversalSoldier.cs:110-115), got {burst_span:.4}s"
    );
    let gap_to_4th = (shots[3].0 - shots[2].0) as f32 / 60.0;
    assert!(
        gap_to_4th >= 0.30 - 1e-4,
        "4th round must fire no earlier than 0.30 s after the 3rd (extraFireDelay = 0.30), got {gap_to_4th:.4}s"
    );
}

#[test]
fn broniversal_serum_lasts_six_and_a_half_seconds_and_revives_corpses() {
    use crate::player::bros::broniversal::RevivedAlly;

    let mut app = bro_app(20);
    app.insert_resource(crate::doodads::DoodadSprites::default());
    run_for(&mut app, 0.05, PlayerInput::default());

    let hero_feet = player_full(&mut app).1;
    app.world_mut().spawn((
        crate::doodads::MookCorpse {
            vel: Vec2::ZERO,
            life: 12.0,
            grounded: true,
            blood_tick: 0.0,
        },
        Sprite::default(),
        Transform::from_xyz(hero_feet.x + 40.0, hero_feet.y + SPRITE_OFFSET_Y, 0.0),
    ));

    step_app(
        &mut app,
        PlayerInput {
            special_just_pressed: true,
            ..Default::default()
        },
    );
    let mut activated = false;
    for _ in 0..16 {
        step_app(&mut app, PlayerInput::default());
        if buffs(&app).broniversal.serum_time > 0.0 {
            activated = true;
            break;
        }
    }
    assert!(
        activated,
        "Broniversal special must activate serum_time (BroniversalSoldier.cs:441)"
    );

    // Let ReviveBlast expand across 40 px and revive the MookCorpse.
    let mut elapsed = 0.0_f32;
    let step_dt = |app: &mut App, elapsed: &mut f32, secs: f32, inp: PlayerInput| {
        let frames = (secs * 60.0).round() as usize;
        let mut held = inp;
        held.fire_just_pressed = false;
        held.special_just_pressed = false;
        for i in 0..frames {
            step_app(app, if i == 0 { inp } else { held });
        }
        *elapsed += frames as f32 / 60.0;
    };

    step_dt(&mut app, &mut elapsed, 0.6, PlayerInput::default());
    let corpses_left = app
        .world_mut()
        .query::<&crate::doodads::MookCorpse>()
        .iter(app.world())
        .count();
    let allies = app
        .world_mut()
        .query::<&RevivedAlly>()
        .iter(app.world())
        .count();
    assert_eq!(corpses_left, 0, "MookCorpse 40 px away must be revived");
    assert_eq!(
        allies, 1,
        "ReviveBlast must spawn one RevivedAlly (ReviveBlast.cs:66-76)"
    );

    // Hero fires -> RevivedAlly copies firing input with delay and fires its own bullet.
    let mut ally_fired = false;
    for i in 0..36 {
        step_app(
            &mut app,
            PlayerInput {
                fire_held: true,
                fire_just_pressed: i == 0,
                ..Default::default()
            },
        );
        elapsed += 1.0 / 60.0;
        let mut bq = app
            .world_mut()
            .query_filtered::<&Bullet, Without<StrikeBox>>();
        if bq
            .iter(app.world())
            .any(|b| b.def.class == "BulletMook" && b.vel.x.abs() > 100.0)
        {
            ally_fired = true;
            break;
        }
    }
    assert!(
        ally_fired,
        "RevivedAlly must fire when the hero fires (BroniversalSoldier.cs:466-477)"
    );

    // Advance to 6.4 s after activation: serum must still be active.
    let to_64 = (6.4 - elapsed).max(0.0);
    step_dt(&mut app, &mut elapsed, to_64, PlayerInput::default());
    assert!(
        buffs(&app).broniversal.serum_time > 0.0,
        "serum_time must still be > 0 at {elapsed:.2} s (serumDuration = 6.5), got {}",
        buffs(&app).broniversal.serum_time
    );

    // Advance to 6.6 s: serum must have expired.
    let to_66 = (6.6 - elapsed).max(0.0);
    step_dt(&mut app, &mut elapsed, to_66, PlayerInput::default());
    assert_eq!(
        buffs(&app).broniversal.serum_time,
        0.0,
        "serum_time must reach 0 by {elapsed:.2} s (serumDuration = 6.5)"
    );
}

#[test]
fn broniversal_can_revive_himself_in_the_death_grace() {
    let setup_frenzy = || {
        let mut app = bro_app(20);
        attach_life_system(&mut app, 2);
        run_for(&mut app, 0.05, PlayerInput::default());
        step_app(
            &mut app,
            PlayerInput {
                special_just_pressed: true,
                ..Default::default()
            },
        );
        for _ in 0..16 {
            step_app(&mut app, PlayerInput::default());
            if buffs(&app).broniversal.serum_time > 0.0 {
                break;
            }
        }
        assert!(buffs(&app).broniversal.serum_time > 0.0);
        let pe = app
            .world_mut()
            .query_filtered::<Entity, With<Player>>()
            .single(app.world())
            .unwrap();
        {
            let mut life = app.world_mut().get_mut::<PlayerLife>(pe).unwrap();
            life.dead = true;
            life.timer = 1.8;
            life.hit_applied = false;
        }
        (app, pe)
    };

    // 1) Killed with serum active, Special after 0.3 s: alive, same lives.
    let (mut app1, pe1) = setup_frenzy();
    run_for(&mut app1, 0.30, PlayerInput::default());
    step_app(
        &mut app1,
        PlayerInput {
            special_just_pressed: true,
            ..Default::default()
        },
    );
    assert!(
        !app1.world().get::<PlayerLife>(pe1).unwrap().dead,
        "Special at 0.3 s during death grace must revive Broniversal (BroniversalSoldier.cs:145-161, 213-220)"
    );
    assert_eq!(
        app1.world().resource::<PlayerLives>().0,
        2,
        "self-revive in death grace must not spend a life (BroniversalSoldier.cs:251-257)"
    );

    // 2) Killed with serum active, Special after 0.65 s (> 0.6267 s): one life lost.
    let (mut app2, pe2) = setup_frenzy();
    run_for(&mut app2, 0.65, PlayerInput::default());
    step_app(
        &mut app2,
        PlayerInput {
            special_just_pressed: true,
            ..Default::default()
        },
    );
    run_for(&mut app2, 0.05, PlayerInput::default());
    assert!(
        app2.world().get::<PlayerLife>(pe2).unwrap().dead,
        "Special after 0.65 s (> 0.6267 s grace cutoff) must not revive Broniversal"
    );
    assert_eq!(
        app2.world().resource::<PlayerLives>().0,
        1,
        "missing the death grace window must deduct one life"
    );
}

#[test]
fn trent_broser_fires_fast_penetrating_rounds() {
    use std::collections::HashSet;

    let mut app = bro_app(47);
    run_for(&mut app, 0.05, PlayerInput::default());
    let hero_feet = player_full(&mut app).1;

    let mut seen: HashSet<Entity> = HashSet::new();
    let mut shots: Vec<(usize, Vec2, Vec2, i32, f32, i32)> = Vec::new();
    let mut peak_shake = 0.0_f32;
    let mut all_sfx = Vec::new();
    let mut all_vfx = Vec::new();

    for frame in 0..24 {
        step_app(
            &mut app,
            PlayerInput {
                fire_held: true,
                fire_just_pressed: frame == 0,
                ..Default::default()
            },
        );
        peak_shake = peak_shake.max(app.world().resource::<crate::vfx::CameraShake>().trauma);
        all_sfx.extend(app.world_mut().resource_mut::<Messages<Sfx>>().drain());
        all_vfx.extend(app.world_mut().resource_mut::<Messages<VfxEvent>>().drain());

        let mut q = app
            .world_mut()
            .query_filtered::<(Entity, &Bullet, &Transform), Without<StrikeBox>>();
        for (e, b, tf) in q.iter(app.world()) {
            if seen.insert(e) {
                shots.push((
                    frame,
                    tf.translation.truncate(),
                    b.vel,
                    b.def.damage,
                    b.def.life,
                    b.pierce_left,
                ));
            }
        }
    }

    assert!(
        shots.len() >= 4,
        "holding Fire for 0.40 s at 0.1 s cadence must fire at least 4 rounds (TrentBroser.cs:11-17), got {}",
        shots.len()
    );
    let dt = 1.0_f32 / 60.0;
    for (i, &(_, pos, vel, dmg, life, pierce)) in shots.iter().enumerate() {
        assert!(
            (vel.x - 800.0).abs() < 1e-3,
            "shot {i} vx must be 800 (TrentBroser.cs:13), got {}",
            vel.x
        );
        assert!(
            vel.y.abs() <= 30.0 + 1e-4,
            "shot {i} |vy| must be <= 30 (TrentBroser.cs:13), got {}",
            vel.y
        );
        assert_eq!(dmg, 4, "shot {i} damage must be 4 (prefab), got {dmg}");
        assert!(
            (life - 0.3).abs() < 1e-3,
            "shot {i} life must be 0.3 s (prefab), got {life}"
        );
        assert_eq!(
            pierce, 2,
            "shot {i} pierce_left must be 2 (prefab maxPenetrations), got {pierce}"
        );
        let spawn_pos = pos - vel * dt;
        assert!(
            (spawn_pos.x - (hero_feet.x + 14.0)).abs() < 0.25
                && (spawn_pos.y - (hero_feet.y + 8.5)).abs() < 0.25,
            "shot {i} muzzle must be (X+14, Y+8.5) = ({}, {}), got {spawn_pos:?}",
            hero_feet.x + 14.0,
            hero_feet.y + 8.5
        );
    }

    for pair in shots.windows(2) {
        let gap = (pair[1].0 - pair[0].0) as f32 / 60.0;
        assert!(
            (gap - 0.10).abs() <= 0.02,
            "shots must maintain 0.1 s cadence (TrentBroser.cs:14), got gap={gap:.4}s between frames {} and {}",
            pair[0].0,
            pair[1].0
        );
    }

    assert!(
        peak_shake >= 0.04,
        "TrentBroser.UseFire must add 0.05 camera shake (TrentBroser.cs:17), got {peak_shake}"
    );
    assert!(
        all_sfx.contains(&Sfx::BroPrimary),
        "TrentBroser.UseFire must emit Sfx::BroPrimary (TrentBroser.cs:15)"
    );
    assert!(
        all_vfx
            .iter()
            .any(|v| matches!(v, VfxEvent::MuzzleFlash { .. })),
        "TrentBroser.FireWeapon must emit MuzzleFlash"
    );
}

#[test]
fn trent_broser_grenade_calls_five_rockets() {
    let mut app = bro_app(47);
    run_for(&mut app, 0.05, PlayerInput::default());
    let ammo_before = player_ammo(&mut app);

    step_app(
        &mut app,
        PlayerInput {
            special_just_pressed: true,
            ..Default::default()
        },
    );
    run_for(&mut app, 0.35, PlayerInput::default());

    assert_eq!(
        player_ammo(&mut app),
        ammo_before - 1,
        "throwing Trent's airstrike grenade must spend 1 special ammo"
    );
    assert_eq!(
        app.world_mut()
            .query::<&AirstrikeBeacon>()
            .iter(app.world())
            .count(),
        1,
        "Trent's special must spawn an AirstrikeBeacon via brodell::spawn_airstrike_beacon"
    );

    // Let the beacon land and its 2.0 s fuse expire to summon the 5 rockets.
    run_for(&mut app, 2.0, PlayerInput::default());

    let rockets: Vec<Vec2> = app
        .world_mut()
        .query::<(&Bullet, &BombardmentRocket)>()
        .iter(app.world())
        .map(|(b, _)| b.vel)
        .collect();
    assert_eq!(
        rockets.len(),
        5,
        "GrenadeAirstrike beacon must call 5 BombardmentRocket entities (GrenadeAirstrike.cs:31-47), got {}",
        rockets.len()
    );
    for vel in rockets {
        assert!(
            vel.x >= 200.0 && vel.x <= 230.0 && (vel.x + vel.y).abs() < 0.01,
            "each BombardmentRocket must dive at 45 degrees (+num, -num) with num in 200..230, got {vel:?}"
        );
    }
}

#[test]
fn dirty_brory_reloads_in_one_point_six_seconds_after_six_shots() {
    use std::collections::HashSet;

    let mut app = bro_app(32);
    run_for(&mut app, 0.05, PlayerInput::default());
    let hero_feet = player_full(&mut app).1;

    let mut seen: HashSet<Entity> = HashSet::new();
    let mut shots: Vec<(usize, Vec2, Vec2, i32, f32, i32)> = Vec::new();
    let mut peak_shake = 0.0_f32;
    let mut all_sfx = Vec::new();
    let mut all_vfx = Vec::new();
    let mut saw_click_frame_2 = false;
    let mut saw_reload_frame_11 = false;
    let mut saw_reload_frame_0_after_11 = false;
    let mut reload_shells = 0usize;
    let mut reload_sfx_time: Option<f32> = None;

    // Press Fire every 0.2 s (12 frames at 60 Hz) for 3.0 s (180 frames).
    for frame in 0..180 {
        let press = frame % 12 == 0;
        step_app(
            &mut app,
            PlayerInput {
                fire_held: press,
                fire_just_pressed: press,
                ..Default::default()
            },
        );
        peak_shake = peak_shake.max(app.world().resource::<crate::vfx::CameraShake>().trauma);
        let frame_sfx: Vec<Sfx> = app
            .world_mut()
            .resource_mut::<Messages<Sfx>>()
            .drain()
            .collect();
        let frame_vfx: Vec<VfxEvent> = app
            .world_mut()
            .resource_mut::<Messages<VfxEvent>>()
            .drain()
            .collect();

        let gun_cell = app
            .world_mut()
            .query_filtered::<&Sprite, With<GunVisual>>()
            .single(app.world())
            .ok()
            .and_then(|s| s.rect)
            .map(|r| {
                (
                    (r.min.x / BODY_SIZE).round() as usize,
                    (r.min.y / BODY_SIZE).round() as usize,
                )
            });

        let mut q = app
            .world_mut()
            .query_filtered::<(Entity, &Bullet, &Transform), Without<StrikeBox>>();
        for (e, b, tf) in q.iter(app.world()) {
            if seen.insert(e) {
                shots.push((
                    frame,
                    tf.translation.truncate(),
                    b.vel,
                    b.def.damage,
                    b.def.life,
                    b.pierce_left,
                ));
            }
        }

        if shots.len() == 6 {
            let since_sixth = (frame - shots[5].0) as f32 / 60.0;
            if press && since_sixth > 0.1 && since_sixth < 0.9 && gun_cell == Some((2, 0)) {
                saw_click_frame_2 = true;
            }
            if gun_cell == Some((11, 0)) {
                saw_reload_frame_11 = true;
            } else if saw_reload_frame_11 && gun_cell == Some((0, 0)) && since_sixth >= 1.45 {
                saw_reload_frame_0_after_11 = true;
            }
            reload_shells += frame_vfx
                .iter()
                .filter(|v| matches!(v, VfxEvent::ShellCasing { .. }))
                .count();
            if since_sixth >= 1.0 && frame_sfx.contains(&Sfx::Reload) && reload_sfx_time.is_none() {
                reload_sfx_time = Some(since_sixth);
            }
        }

        all_sfx.extend(frame_sfx);
        all_vfx.extend(frame_vfx);
        if shots.len() >= 7 {
            break;
        }
    }

    assert!(
        shots.len() >= 7,
        "pressing Fire every 0.2 s for 3 s must fire 6 rounds, reload 1.6 s, then fire the 7th (DirtyHarry.cs:25-105), got {}",
        shots.len()
    );

    let dt = 1.0_f32 / 60.0;
    for (i, &(_, pos, vel, dmg, life, pierce)) in shots.iter().take(7).enumerate() {
        assert!(
            (vel.x - 750.0).abs() < 1e-3,
            "shot {i} vx must be 750 (DirtyHarry.cs:28), got {}",
            vel.x
        );
        assert!(
            vel.y.abs() <= 10.0 + 1e-4,
            "shot {i} |vy| must be <= 10 (DirtyHarry.cs:52), got {}",
            vel.y
        );
        assert_eq!(dmg, 4, "shot {i} damage must be 4 (prefab), got {dmg}");
        assert!(
            (life - 0.3).abs() < 1e-3,
            "shot {i} life must be 0.3 s (prefab), got {life}"
        );
        assert_eq!(
            pierce, 2,
            "shot {i} pierce_left must be 2 (prefab maxPenetrations), got {pierce}"
        );
        let spawn_pos = pos - vel * dt;
        assert!(
            (spawn_pos.x - (hero_feet.x + 14.0)).abs() < 0.25
                && (spawn_pos.y - (hero_feet.y + 8.5)).abs() < 0.25,
            "shot {i} muzzle must be (X+14, Y+8.5) = ({}, {}), got {spawn_pos:?}",
            hero_feet.x + 14.0,
            hero_feet.y + 8.5
        );
    }

    let gap_6_to_7 = (shots[6].0 - shots[5].0) as f32 / 60.0;
    assert!(
        (1.46..=1.75).contains(&gap_6_to_7),
        "7th shot must arrive between 1.46 s and 1.75 s after the 6th (DirtyHarry.cs:56-57), got {gap_6_to_7:.4} s"
    );
    assert!(
        saw_click_frame_2,
        "pressing Fire while fire_delay > 0.55 must show gun frame 2 (DirtyHarry.cs:39-42)"
    );
    assert!(
        saw_reload_frame_11,
        "reload at 0.6 s left must show gun frame 11 (DirtyHarry.cs:74-75)"
    );
    assert_eq!(
        reload_shells, 6,
        "reload at 0.6 s left must eject 6 shell casings (DirtyHarry.cs:76), got {reload_shells}"
    );
    assert!(
        reload_sfx_time.is_some_and(|t| (1.10..=1.25).contains(&t)),
        "reload sound must play around 0.45 s left (~1.15 s after 6th shot, DirtyHarry.cs:86), got {reload_sfx_time:?}"
    );
    assert!(
        saw_reload_frame_0_after_11,
        "reload at 0.1 s left must return gun sprite to frame 0 (DirtyHarry.cs:96-97)"
    );
    assert!(
        peak_shake >= 0.14,
        "DirtyHarry.UseFire must add 0.15 camera shake (DirtyHarry.cs:31), got {peak_shake}"
    );
    assert!(
        all_sfx.contains(&Sfx::Magnum),
        "DirtyHarry.UseFire must emit Sfx::Magnum (DirtyHarry.cs:29)"
    );
    assert!(
        all_vfx
            .iter()
            .any(|v| matches!(v, VfxEvent::MuzzleFlash { .. })),
        "DirtyHarry.FireWeapon must emit MuzzleFlash (DirtyHarry.cs:51)"
    );
}

#[test]
fn dirty_brory_melee_is_a_punch() {
    let mut app = bro_app(32);
    run_for(&mut app, 0.05, PlayerInput::default());
    let hero_feet = player_full(&mut app).1;
    let mook = spawn_mook(&mut app, Vec2::new(hero_feet.x + 14.0, 8.0), 10);

    let mut saw_punch_cell = false;
    let mut saw_bat_row = false;
    let mut saw_gun_hidden = false;

    for frame in 0..30 {
        step_app(
            &mut app,
            PlayerInput {
                melee_just_pressed: frame == 0,
                ..Default::default()
            },
        );
        let rect = app
            .world_mut()
            .query_filtered::<&Sprite, With<Player>>()
            .single(app.world())
            .unwrap()
            .rect
            .unwrap();
        let col = (rect.min.x / BODY_SIZE).round() as usize;
        let row = (rect.min.y / BODY_SIZE).round() as usize;
        if row == 8 && (25..=33).contains(&col) {
            saw_punch_cell = true;
            let gun_vis = *app
                .world_mut()
                .query_filtered::<&Visibility, With<GunVisual>>()
                .single(app.world())
                .unwrap();
            if gun_vis == Visibility::Hidden {
                saw_gun_hidden = true;
            }
        }
        if matches!(row, 5 | 6) {
            saw_bat_row = true;
        }
    }

    assert!(
        saw_punch_cell,
        "DirtyBrory melee must use BroBase punch row 8 cols 25..=33 (prefab meleeType = Punch)"
    );
    assert!(
        !saw_bat_row,
        "DirtyBrory must never display bat rows 5 or 6 (DirtyHarry.cs:107-204 is unreachable)"
    );
    assert!(
        saw_gun_hidden,
        "DirtyBrory gun must be hidden during punch melee (C5)"
    );
    let hp_after = app
        .world()
        .get::<crate::doodads::MookExtra>(mook)
        .expect("Mook with hp 10 must survive a single 4-dmg punch")
        .hp;
    assert_eq!(
        hp_after, 6,
        "DirtyBrory punch melee must deal 4 damage (10 -> 6, BroBase.PerformPunchAttack), got hp={hp_after}"
    );
}

#[test]
fn dirty_brory_molotov_splits_into_four_fires() {
    use std::collections::HashSet;

    let mut app = bro_app(32);
    {
        let mut grid = app.world_mut().resource_mut::<TerrainGrid>();
        for row in 1..grid.height {
            grid.cells[row][16] = 2;
        }
        let hp = TerrainHealth::from_grid(&grid);
        app.insert_resource(hp);
    }
    run_for(&mut app, 0.05, PlayerInput::default());
    let ammo_before = player_ammo(&mut app);

    step_app(
        &mut app,
        PlayerInput {
            special_just_pressed: true,
            ..Default::default()
        },
    );

    let mut seen: HashSet<Entity> = HashSet::new();
    let mut children: Vec<(Vec2, &'static str)> = Vec::new();
    let mut saw_fire_patches = 0usize;

    for _ in 0..120 {
        step_app(&mut app, PlayerInput::default());
        let mut q = app
            .world_mut()
            .query_filtered::<(Entity, &Grenade), With<MolotovFire>>();
        for (e, g) in q.iter(app.world()) {
            if seen.insert(e) {
                children.push((g.vel, g.def.class));
            }
        }
        let patches = app
            .world_mut()
            .query::<&crate::doodads::FirePatch>()
            .iter(app.world())
            .count();
        saw_fire_patches = saw_fire_patches.max(patches);
    }

    assert_eq!(
        player_ammo(&mut app),
        ammo_before - 1,
        "throwing Dirty Brory's Molotov must spend 1 special ammo"
    );
    assert_eq!(
        children.len(),
        4,
        "GrenadeMolotov must split into 4 MolotovFire children on first bounce (GrenadeMolotov.cs:54-65), got {}",
        children.len()
    );
    for (i, (vel, class)) in children.iter().enumerate() {
        assert_eq!(
            *class, "GrenadeMolotovFire",
            "child {i} must be GrenadeMolotovFire"
        );
        let speed = vel.length();
        assert!(
            (205.0..=265.0).contains(&speed),
            "child {i} speed must be in 210..=260 (GrenadeMolotov.cs:55-64), got {speed:.2}"
        );
    }
    assert!(
        saw_fire_patches >= 3,
        "GrenadeMolotov must burn ground across radius 64 (GrenadeMolotov.cs:50), got {saw_fire_patches}"
    );

    // Part 2: Molotov also detonates on any living enemy unit within 24 px
    // (`GrenadeMolotov.RunMovement`, `GrenadeMolotov.cs:70-79`).
    let mut app2 = bro_app(32);
    run_for(&mut app2, 0.05, PlayerInput::default());
    let hero_feet = player_full(&mut app2).1;
    let target = spawn_mook(&mut app2, Vec2::new(hero_feet.x + 28.0, 8.0), 10);
    step_app(
        &mut app2,
        PlayerInput {
            special_just_pressed: true,
            ..Default::default()
        },
    );
    let mut seen2: HashSet<Entity> = HashSet::new();
    for _ in 0..35 {
        step_app(&mut app2, PlayerInput::default());
        let mut q = app2
            .world_mut()
            .query_filtered::<(Entity, &Grenade), With<MolotovFire>>();
        for (e, _) in q.iter(app2.world()) {
            seen2.insert(e);
        }
        if seen2.len() == 4 {
            break;
        }
    }
    assert_eq!(
        seen2.len(),
        4,
        "Molotov hitting a unit within 24 px must detonate and spawn 4 MolotovFire children (GrenadeMolotov.cs:70-79), got {}",
        seen2.len()
    );
    // Step one more frame so `resolve_doodad_hits` resolves the StrikeBoxes
    // spawned by `update_grenades` on the detonation frame.
    step_app(&mut app2, PlayerInput::default());
    let hp_after = app2
        .world()
        .get::<crate::doodads::MookExtra>(target)
        .expect("10-hp mook must survive initial Molotov fire impact")
        .hp;
    assert!(
        hp_after < 10,
        "Molotov unit-proximity detonation must damage the target mook (GrenadeMolotov.cs:51, 72), got hp={hp_after}"
    );
}

#[test]
fn broddock_cooking_shortens_the_fuse() {
    // 1) Hold Fire for 0.05 s (<= 0.15 s threshold) -> full fuse `(2 + r) * 0.5` in 1.0..=1.5 s.
    let mut short_app = bro_app(21);
    run_for(&mut short_app, 0.05, PlayerInput::default());
    run_for(
        &mut short_app,
        0.05,
        PlayerInput {
            fire_held: true,
            fire_just_pressed: true,
            ..Default::default()
        },
    );
    // Release Fire -> throws cooked grenade (`ColJamesBrodock.cs:165-172`).
    step_app(&mut short_app, PlayerInput::default());

    let short_bullets: Vec<Bullet> = short_app
        .world_mut()
        .query_filtered::<&Bullet, With<CookedGrenade>>()
        .iter(short_app.world())
        .cloned()
        .collect();
    assert_eq!(
        short_bullets.len(),
        1,
        "releasing Fire after 0.05 s cook must throw exactly 1 grenade (ColJamesBrodock.cs:165-185)"
    );
    let sb = &short_bullets[0];
    assert_eq!(
        sb.def.class, "GrenadePrimaryFire",
        "Broddock primary must use primaryGrenade GrenadePrimaryFire (ColJamesBrodock.prefab)"
    );
    assert!(
        (1.0..=1.5).contains(&sb.life),
        "0.05 s cook (<= 0.15 s) must keep remaining life in 1.0..=1.5 s (ColJamesBrodock.cs:183, Shrapnel.cs:204), got {:.4}",
        sb.life
    );
    assert!(
        (sb.vel.x - 200.0).abs() < 1e-3 && (sb.vel.y - 95.0).abs() < 1e-3,
        "standing primary launch velocity must be (200, 95) (ColJamesBrodock.prefab shootGrenadeSpeedX/Y), got {:?}",
        sb.vel
    );

    // 2) Hold Fire for 0.9 s (> 0.15 s) -> shortened fuse `base * (1 - 0.9 / 1.5)` in 0.4..=0.6 s.
    let mut long_app = bro_app(21);
    run_for(&mut long_app, 0.05, PlayerInput::default());
    run_for(
        &mut long_app,
        0.9,
        PlayerInput {
            fire_held: true,
            fire_just_pressed: true,
            ..Default::default()
        },
    );
    step_app(&mut long_app, PlayerInput::default());

    let long_bullets: Vec<Bullet> = long_app
        .world_mut()
        .query_filtered::<&Bullet, With<CookedGrenade>>()
        .iter(long_app.world())
        .cloned()
        .collect();
    assert_eq!(
        long_bullets.len(),
        1,
        "releasing Fire after 0.9 s cook must throw exactly 1 grenade (ColJamesBrodock.cs:165-185)"
    );
    let lb = &long_bullets[0];
    assert!(
        (0.4..=0.6).contains(&lb.life),
        "0.9 s cook must shorten remaining life to 0.4..=0.6 s (ColJamesBrodock.cs:183), got {:.4}",
        lb.life
    );
    assert!(
        (lb.vel.x - 200.0).abs() < 1e-3 && (lb.vel.y - 95.0).abs() < 1e-3,
        "standing primary launch velocity after 0.9 s cook must be (200, 95), got {:?}",
        lb.vel
    );

    // 3) Ducking + Down throw uses short arc `(60, 25)` from `Y + 7` (`ColJamesBrodock.cs:96-99`).
    let mut duck_app = bro_app(21);
    run_for(&mut duck_app, 0.05, PlayerInput::default());
    let feet_y = player_full(&mut duck_app).1.y;
    run_for(
        &mut duck_app,
        0.05,
        PlayerInput {
            move_y: -1.0,
            fire_held: true,
            fire_just_pressed: true,
            ..Default::default()
        },
    );
    step_app(
        &mut duck_app,
        PlayerInput {
            move_y: -1.0,
            ..Default::default()
        },
    );
    let (db, dtf) = duck_app
        .world_mut()
        .query_filtered::<(&Bullet, &Transform), With<CookedGrenade>>()
        .iter(duck_app.world())
        .next()
        .expect("ducking release must spawn CookedGrenade");
    assert!(
        (db.vel.x - 60.0).abs() < 1e-3 && (db.vel.y - 25.0).abs() < 1e-3,
        "ducking + Down launch velocity must be (60, 25) (ColJamesBrodock.cs:98), got {:?}",
        db.vel
    );
    assert!(
        (dtf.translation.y - (feet_y + 7.0)).abs() < 0.25,
        "ducking + Down spawn Y must be Y + 7 (ColJamesBrodock.cs:98), got {:.2} vs {:.2}",
        dtf.translation.y,
        feet_y + 7.0
    );
}

#[test]
fn broddock_overcooked_grenade_leaves_by_itself() {
    use std::collections::HashSet;

    let mut app = bro_app(21);
    run_for(&mut app, 0.05, PlayerInput::default());

    let mut seen: HashSet<Entity> = HashSet::new();
    let mut saw_somersault = false;
    let steps = (1.6_f32 * 60.0).round() as usize;
    for i in 0..steps {
        step_app(
            &mut app,
            PlayerInput {
                fire_held: true,
                fire_just_pressed: i == 0,
                ..Default::default()
            },
        );
        let mut q = app
            .world_mut()
            .query_filtered::<(Entity, &Bullet), Without<StrikeBox>>();
        for (e, _) in q.iter(app.world()) {
            seen.insert(e);
        }
        let pe = app
            .world_mut()
            .query_filtered::<Entity, With<Player>>()
            .single(app.world())
            .unwrap();
        if let Some(rect) = app.world().get::<Sprite>(pe).and_then(|s| s.rect) {
            let col = (rect.min.x / 32.0).round() as usize;
            let row = (rect.min.y / 32.0).round() as usize;
            if row == 10 && (10..=21).contains(&col) {
                saw_somersault = true;
            }
        }
    }

    let vel = player_full(&mut app).0.vel;
    assert_eq!(
        seen.len(),
        1,
        "holding Fire for 1.6 s must throw exactly 1 overcooked grenade at 1.5 s (ColJamesBrodock.cs:145-160), got {}",
        seen.len()
    );
    assert!(
        vel.y > 0.0,
        "overcooked grenade at 1.5 s must launch Broddock upward (vy > 0, ColJamesBrodock.cs:147-158), got vy={:.2}",
        vel.y
    );
    assert!(
        saw_somersault,
        "overcooked grenade must trigger front somersault cells (10..=21, 10) (ColJamesBrodock.cs:157, 217)"
    );

    // Death while cooking throws the grenade exactly once (`ColJamesBrodock.cs:187-194`).
    let mut death_app = bro_app(21);
    run_for(&mut death_app, 0.05, PlayerInput::default());
    run_for(
        &mut death_app,
        0.4,
        PlayerInput {
            fire_held: true,
            fire_just_pressed: true,
            ..Default::default()
        },
    );
    let pe = death_app
        .world_mut()
        .query_filtered::<Entity, With<Player>>()
        .single(death_app.world())
        .unwrap();
    death_app
        .world_mut()
        .get_mut::<PlayerLife>(pe)
        .unwrap()
        .dead = true;
    let mut death_seen: HashSet<Entity> = HashSet::new();
    for _ in 0..5 {
        step_app(
            &mut death_app,
            PlayerInput {
                fire_held: true,
                ..Default::default()
            },
        );
        let mut q = death_app
            .world_mut()
            .query_filtered::<(Entity, &Bullet), With<CookedGrenade>>();
        for (e, _) in q.iter(death_app.world()) {
            death_seen.insert(e);
        }
    }
    assert_eq!(
        death_seen.len(),
        1,
        "dying while cooking must throw the grenade exactly once (ColJamesBrodock.cs:187-194), got {}",
        death_seen.len()
    );
}

#[test]
fn broddock_special_uses_the_primary_arc() {
    use crate::player::specials::{ClusterChild, ClusterWaves};

    let mut app = bro_app(21);
    run_for(&mut app, 0.05, PlayerInput::default());
    let ammo_before = player_ammo(&mut app);

    step_app(
        &mut app,
        PlayerInput {
            special_just_pressed: true,
            ..Default::default()
        },
    );

    assert_eq!(
        player_ammo(&mut app),
        ammo_before - 1,
        "Broddock special must deduct 1 ammo immediately on FL0 (ColJamesBrodock.cs:44, 72-75)"
    );

    let grenades: Vec<(Vec2, &'static str, Option<ClusterWaves>)> = app
        .world_mut()
        .query::<(&Grenade, Option<&ClusterWaves>)>()
        .iter(app.world())
        .map(|(g, cw)| (g.vel, g.def.class, cw.copied()))
        .collect();
    assert_eq!(
        grenades.len(),
        1,
        "Broddock special must spawn 1 GrenadeCluster on FL0 (ColJamesBrodock.cs:46-54, 72-75)"
    );
    let (vel, class, waves) = grenades[0];
    assert_eq!(class, "GrenadeCluster");
    // Account for the single `update_grenades` gravity step (`GRAVITY * dt`) in the same frame.
    let dt = 1.0_f32 / 60.0;
    let launch_vel = Vec2::new(vel.x, vel.y + GRAVITY * dt);
    assert!(
        (launch_vel.x - 200.0).abs() < 1e-3 && (launch_vel.y - 95.0).abs() < 1e-3,
        "GrenadeCluster must launch on Broddock's primary arc (200, 95) (ColJamesBrodock.cs:53), got {launch_vel:?}"
    );
    assert_eq!(
        waves,
        Some(ClusterWaves {
            left: 3,
            delay: 0.2,
            force_m: 0.5,
            child: ClusterChild::Shrapnel,
        }),
        "Broddock GrenadeCluster must carry 3-wave Shrapnel ClusterWaves (GrenadeCluster.cs:10-41)"
    );
}

#[test]
fn demolition_bro_second_press_detonates_the_bomb() {
    let mut app = bro_app(36);
    run_for(&mut app, 0.05, PlayerInput::default());

    // First press spawns one bomb with velocity (100, 100) (`DemolitionBro.cs:29, 47`).
    step_app(
        &mut app,
        PlayerInput {
            fire_held: true,
            fire_just_pressed: true,
            ..Default::default()
        },
    );
    let shots = bullets(&mut app);
    let bomb_count = app
        .world_mut()
        .query_filtered::<Entity, With<DemolitionBomb>>()
        .iter(app.world())
        .count();
    assert_eq!(
        shots.len(),
        1,
        "first Fire press must spawn exactly one DemolitionBroBomb (DemolitionBro.cs:29)"
    );
    assert_eq!(bomb_count, 1, "bomb must carry DemolitionBomb marker");
    let v = shots[0].0.vel;
    assert!(
        (v.x - 100.0).abs() < 1e-2 && (v.y - 100.0).abs() < 1e-2,
        "DemolitionBroBomb must launch with velocity (100, 100) (DemolitionBro.cs:29), got {v:?}"
    );

    // Wait 0.5 s, place a Mook 40 px away in the same row, then press Fire a second time.
    run_for(&mut app, 0.5, PlayerInput::default());
    let mid_shots = bullets(&mut app);
    assert_eq!(mid_shots.len(), 1, "bomb must still be alive at 0.5 s");
    let bomb_pos = mid_shots[0].1;
    let mook = spawn_mook(&mut app, Vec2::new(bomb_pos.x + 40.0, 8.0), 3);

    step_app(
        &mut app,
        PlayerInput {
            fire_held: true,
            fire_just_pressed: true,
            ..Default::default()
        },
    );
    assert!(
        bullets(&mut app).is_empty(),
        "second Fire press must detonate and remove the active bomb (DemolitionBro.cs:19-25)"
    );

    // A third press before 0.65 s (`fireDelay = 0.65f`) must do nothing.
    run_for(&mut app, 0.3, PlayerInput::default());
    step_app(
        &mut app,
        PlayerInput {
            fire_held: true,
            fire_just_pressed: true,
            ..Default::default()
        },
    );
    assert!(
        bullets(&mut app).is_empty(),
        "third Fire press before 0.65 s fireDelay must do nothing (DemolitionBro.cs:24)"
    );

    // Within 0.6 s of detonation, the cross blast kills the Mook 40 px away.
    run_for(&mut app, 0.3, PlayerInput::default());
    let alive = app
        .world()
        .get::<crate::doodads::Mook>(mook)
        .is_some_and(|m| m.alive);
    assert!(
        !alive,
        "BombermanStyleExplosion cross blast must kill Mook 40 px away within 0.6 s (BombermanStyleExplosion.cs:35-62)"
    );
}

#[test]
fn demolition_bro_cross_blast_spares_the_diagonal() {
    let mut app = bro_app(36);
    run_for(&mut app, 0.05, PlayerInput::default());

    step_app(
        &mut app,
        PlayerInput {
            fire_held: true,
            fire_just_pressed: true,
            ..Default::default()
        },
    );
    run_for(&mut app, 0.5, PlayerInput::default());
    let bomb_pos = bullets(&mut app)
        .first()
        .expect("bomb must exist before detonation")
        .1;

    let mook_east = spawn_mook(&mut app, Vec2::new(bomb_pos.x + 48.0, 8.0), 3);
    let mook_diag = spawn_mook(&mut app, Vec2::new(bomb_pos.x + 48.0, 8.0 + 48.0), 3);

    step_app(
        &mut app,
        PlayerInput {
            fire_held: true,
            fire_just_pressed: true,
            ..Default::default()
        },
    );
    run_for(&mut app, 0.6, PlayerInput::default());

    let east_alive = app
        .world()
        .get::<crate::doodads::Mook>(mook_east)
        .is_some_and(|m| m.alive);
    assert!(
        !east_alive,
        "Mook at (+48, 0) along the cross arm must die (BombermanStyleExplosion.cs:39-48)"
    );

    let diag_alive = app
        .world()
        .get::<crate::doodads::Mook>(mook_diag)
        .is_some_and(|m| m.alive);
    let diag_hp = app
        .world()
        .get::<crate::doodads::MookExtra>(mook_diag)
        .map(|e| e.hp)
        .unwrap_or(0);
    assert!(
        diag_alive && diag_hp == 3,
        "Mook at (+48, +48) off the cross axes must survive untouched (BombermanStyleExplosion.cs:39-60), alive={diag_alive} hp={diag_hp}"
    );
}

#[test]
fn demolition_bro_freeze_grenade_freezes_on_first_bounce() {
    let mut app = bro_app(36);
    app.insert_resource(crate::doodads::DoodadSprites::default());
    app.add_systems(Update, crate::doodads::update_mooks.after(update_player));
    run_for(&mut app, 0.05, PlayerInput::default());

    let ammo_before = player_ammo(&mut app);
    // Freeze grenade thrown from (56, 16) with (200, 150) lands near x = 115 px.
    let mook = spawn_mook(&mut app, Vec2::new(124.0, 8.0), 5);
    app.world_mut()
        .get_mut::<crate::doodads::Mook>(mook)
        .unwrap()
        .fire_timer = 10.0;

    step_app(
        &mut app,
        PlayerInput {
            special_just_pressed: true,
            ..Default::default()
        },
    );

    // Step until the grenade spawns and then detonates on its first bounce (< 0.7 s).
    let mut saw_grenade = false;
    let mut impacted_at = None;
    for step in 0..45 {
        step_app(&mut app, PlayerInput::default());
        let count = app
            .world_mut()
            .query_filtered::<&Grenade, With<FreezeBomb>>()
            .iter(app.world())
            .count();
        if count > 0 {
            saw_grenade = true;
        } else if saw_grenade {
            impacted_at = Some(step as f32 / 60.0);
            break;
        }
    }
    assert!(saw_grenade, "Special must throw a FreezeBomb grenade");
    assert!(
        impacted_at.is_some_and(|t| t < 0.7),
        "FreezeBomb must die on first bounce well before full fuse (DemolitionBroFreezeBomb.prefab deathOnBounce=1), impacted_at={impacted_at:?}"
    );
    assert_eq!(
        player_ammo(&mut app),
        ammo_before - 1,
        "FreezeBomb must spend 1 special ammo"
    );

    // Advance one frame so the initial FreezePulse is processed, then snapshot position.
    step_app(&mut app, PlayerInput::default());
    let pos_at_freeze = app
        .world()
        .get::<Transform>(mook)
        .expect("Mook must survive FreezeBomb")
        .translation
        .truncate();

    // Run for 2.0 s: Mook within 24 px of impact must not move and keeps full hp.
    run_for(&mut app, 2.0, PlayerInput::default());
    let mook_ref = app
        .world()
        .get::<crate::doodads::Mook>(mook)
        .expect("Mook must still exist after 2 s");
    let mook_extra = app
        .world()
        .get::<crate::doodads::MookExtra>(mook)
        .expect("MookExtra must exist");
    let pos_after = app
        .world()
        .get::<Transform>(mook)
        .unwrap()
        .translation
        .truncate();

    assert!(mook_ref.alive, "FreezeExplosion must not kill the Mook");
    assert_eq!(
        mook_extra.hp, 5,
        "FreezeExplosion deals 0 damage; Mook must keep full hp (FreezeExplosion.prefab damageUnits=0)"
    );
    assert!(
        (pos_after.x - pos_at_freeze.x).abs() < 1e-2,
        "frozen Mook must not move for 2 s (FreezeExplosion.prefab freezeUnits=1), moved from {} to {}",
        pos_at_freeze.x,
        pos_after.x
    );
}

#[test]
fn bronnar_drives_the_car_and_explodes_it_on_the_second_press() {
    let mut app = bro_app(43);
    // Widen the test arena so the car has plenty of flat runway to drive right.
    {
        let mut grid = app.world_mut().resource_mut::<TerrainGrid>();
        grid.width = 40;
        for row in &mut grid.cells {
            row.resize(40, 0);
        }
        for row in &mut grid.back {
            row.resize(40, 0);
        }
        grid.cells[0].fill(2);
    }
    run_for(&mut app, 0.1, PlayerInput::default());
    let (hero_start, _, _) = player_state(&mut app);

    // Launch RC car on FL0 via Special (`BronnarJensen.cs:24-74`).
    step_app(
        &mut app,
        PlayerInput {
            special_just_pressed: true,
            ..Default::default()
        },
    );
    let car_x0 = app
        .world_mut()
        .query::<(&RemoteControlCar, &Transform)>()
        .iter(app.world())
        .next()
        .expect("Special must spawn a RemoteControlCar on FL0 (BronnarJensen.cs:35-74)")
        .1
        .translation
        .x;

    // Drive Right for 0.3 s, then press Fire at ~0.3 s: must NOT explode before 0.56 s
    // (`BronnarJensen.cs:133`).
    run_for(
        &mut app,
        0.3,
        PlayerInput {
            move_x: 1.0,
            ..Default::default()
        },
    );
    step_app(
        &mut app,
        PlayerInput {
            move_x: 1.0,
            fire_just_pressed: true,
            fire_held: true,
            ..Default::default()
        },
    );
    assert_eq!(
        app.world_mut()
            .query::<&RemoteControlCar>()
            .iter(app.world())
            .count(),
        1,
        "Fire press at 0.3 s must not explode the RC car before 0.56 s (BronnarJensen.cs:133)"
    );

    // Finish the remaining 0.2 s of Right input (0.5 s total driving Right).
    for _ in 0..11 {
        step_app(
            &mut app,
            PlayerInput {
                move_x: 1.0,
                ..Default::default()
            },
        );
    }
    let car_x1 = app
        .world_mut()
        .query::<(&RemoteControlCar, &Transform)>()
        .iter(app.world())
        .next()
        .expect("RC car must still be alive at 0.5 s")
        .1
        .translation
        .x;
    let (hero_mid, _, _) = player_state(&mut app);
    let car_dx = car_x1 - car_x0;
    assert!(
        (50.0..=70.0).contains(&car_dx),
        "holding Right for 0.5 s at speed 130 must move the RC car by 50..=70 px (got {car_dx})"
    );
    assert!(
        (hero_mid.x - hero_start.x).abs() < 1.0,
        "hero must stand still while driving the RC car (BronnarJensen.cs:114-142), moved {} -> {}",
        hero_start.x,
        hero_mid.x
    );

    // Wait to ~0.8 s, place a Mook 30 px from the car, and press Fire to detonate.
    run_for(&mut app, 0.3, PlayerInput::default());
    let car_pos_before_boom = app
        .world_mut()
        .query::<(&RemoteControlCar, &Transform)>()
        .iter(app.world())
        .next()
        .expect("RC car must still be alive at 0.8 s")
        .1
        .translation
        .truncate();
    let mook = spawn_mook(&mut app, Vec2::new(car_pos_before_boom.x + 30.0, 8.0), 5);

    step_app(
        &mut app,
        PlayerInput {
            fire_just_pressed: true,
            fire_held: true,
            ..Default::default()
        },
    );
    assert_eq!(
        app.world_mut()
            .query::<&RemoteControlCar>()
            .iter(app.world())
            .count(),
        0,
        "Fire press at 0.8 s (> 0.56 s) must detonate and remove the RC car (BronnarJensen.cs:133-138)"
    );
    assert!(
        app.world().get::<crate::doodads::Mook>(mook).is_none(),
        "RC car detonation (damage 50, range 50) must kill a Mook 30 px away (RemoteControlExplosiveCar.cs:92-112)"
    );
}

#[test]
fn bronnar_car_explodes_when_its_owner_dies() {
    let mut app = bro_app(43);
    app.add_systems(
        Update,
        crate::doodads::update_enemy_bullets.after(update_boondock_companions),
    );
    run_for(&mut app, 0.1, PlayerInput::default());
    let (hero_feet, _, _) = player_state(&mut app);

    // Launch RC car and drive it away from the hero.
    step_app(
        &mut app,
        PlayerInput {
            special_just_pressed: true,
            ..Default::default()
        },
    );
    run_for(
        &mut app,
        0.35,
        PlayerInput {
            move_x: 1.0,
            ..Default::default()
        },
    );
    let car_pos = app
        .world_mut()
        .query::<(&RemoteControlCar, &Transform)>()
        .iter(app.world())
        .next()
        .expect("RC car must be alive before hero death")
        .1
        .translation
        .truncate();

    app.world_mut()
        .resource_mut::<Messages<Explosion>>()
        .clear();

    // Spawn a fatal EnemyBullet hitting the hero (`BronnarJensen.Death`, `BronnarJensen.cs:157-164`).
    app.world_mut().spawn((
        crate::doodads::EnemyBullet {
            vel: Vec2::new(-180.0, 0.0),
            life: 1.0,
        },
        Sprite::default(),
        Transform::from_xyz(hero_feet.x + 8.0, hero_feet.y + 9.5, Z_BULLET),
    ));

    let mut booms: Vec<Explosion> = Vec::new();
    for _ in 0..8 {
        step_app(&mut app, PlayerInput::default());
        booms.extend(
            app.world_mut()
                .resource_mut::<Messages<Explosion>>()
                .drain(),
        );
    }

    assert_eq!(
        app.world_mut()
            .query::<&RemoteControlCar>()
            .iter(app.world())
            .count(),
        0,
        "owner death must explode and remove the RC car (BronnarJensen.cs:157-164)"
    );
    let car_boom = booms.iter().find(|b| (b.radius - 50.0).abs() < 1e-2);
    assert!(
        car_boom.is_some(),
        "owner death must write an Explosion with radius 50 (booms={booms:?})"
    );
    let boom_pos = car_boom.unwrap().pos;
    assert!(
        (boom_pos.x - car_pos.x).abs() < 20.0
            && (boom_pos.y - (car_pos.y - SPRITE_OFFSET_Y)).abs() < 20.0,
        "Explosion must be written at the RC car (car_pos={car_pos:?}, boom_pos={boom_pos:?})"
    );
}

#[test]
fn bronnar_sticky_grenade_sticks_to_side_walls() {
    let mut app = bro_app(43);
    // Place a vertical solid wall at col 7 (x = 112, left face x = 104), rows 1..=5.
    {
        let mut grid = app.world_mut().resource_mut::<TerrainGrid>();
        for row in &mut grid.cells[1..=5] {
            row[7] = 2;
        }
    }
    run_for(&mut app, 0.1, PlayerInput::default());

    // Fire first sticky grenade (`BronnarJensen.cs:76-109`).
    step_app(
        &mut app,
        PlayerInput {
            fire_just_pressed: true,
            fire_held: true,
            ..Default::default()
        },
    );
    let first = app
        .world_mut()
        .query_filtered::<(Entity, &Bullet), Without<StrikeBox>>()
        .iter(app.world())
        .next()
        .expect("Fire must spawn a GrenadeStickyPrimary")
        .0;

    let mut stuck_pos: Option<Vec2> = None;
    let mut stuck_held_frames = 0u32;
    let mut exploded_at: Option<f32> = None;
    let mut second_fired_early = false;
    let mut second_fired_after_delay = false;

    for step in 1..=120 {
        let elapsed = step as f32 / 60.0;
        // Attempt a second shot at 0.30 s (must be blocked by fireDelay = 0.6 s)
        // and again at 0.65 s (must succeed).
        let try_early = step == 18;
        let try_ready = step == 39;
        let input = if try_early || try_ready {
            PlayerInput {
                fire_just_pressed: true,
                fire_held: true,
                ..Default::default()
            }
        } else {
            PlayerInput::default()
        };
        step_app(&mut app, input);

        let all_ids: Vec<Entity> = app
            .world_mut()
            .query_filtered::<Entity, (With<Bullet>, Without<StrikeBox>)>()
            .iter(app.world())
            .collect();
        if try_early && all_ids.iter().any(|&e| e != first) {
            second_fired_early = true;
        }
        if try_ready && all_ids.iter().any(|&e| e != first) {
            second_fired_after_delay = true;
        }

        if let (Some(b), Some(tf)) = (
            app.world().get::<Bullet>(first),
            app.world().get::<Transform>(first),
        ) {
            let pos = tf.translation.truncate();
            if b.vel == Vec2::ZERO && pos.x > 96.0 && pos.x < 108.0 {
                if let Some(sp) = stuck_pos {
                    if sp.distance(pos) < 0.5 {
                        stuck_held_frames += 1;
                    }
                } else {
                    stuck_pos = Some(pos);
                }
            }
        } else if exploded_at.is_none() {
            let booms: Vec<Explosion> = app
                .world_mut()
                .resource_mut::<Messages<Explosion>>()
                .drain()
                .collect();
            if booms
                .iter()
                .any(|b| (b.radius - 40.0).abs() < 1e-2 && b.damage == 15)
            {
                exploded_at = Some(elapsed);
            }
        }
    }

    assert!(
        stuck_pos.is_some() && stuck_held_frames >= 30,
        "sticky grenade must stop on the side wall and stay clung there (stuck_pos={stuck_pos:?}, held={stuck_held_frames}, GrenadeStickyPrimary.cs:81-118)"
    );
    assert!(
        exploded_at.is_some_and(|t| (t - 1.5).abs() <= 0.1),
        "sticky grenade must explode 1.5 s after launch (±0.1 s), exploded_at={exploded_at:?} (GrenadeStickyPrimary.prefab life=1.5)"
    );
    assert!(
        !second_fired_early,
        "next shot must not fire before fireDelay = 0.6 s (BronnarJensen.cs:84)"
    );
    assert!(
        second_fired_after_delay,
        "next shot must fire once fireDelay = 0.6 s has elapsed (BronnarJensen.cs:84)"
    );
}

#[test]
fn broney_ross_alternates_two_muzzles() {
    use std::collections::HashSet;

    let mut app = bro_app(41);
    run_for(&mut app, 0.1, PlayerInput::default());
    let (hero_feet, _, _) = player_state(&mut app);

    let dt = 1.0_f32 / 60.0;
    let mut seen: HashSet<Entity> = HashSet::new();
    let mut shots: Vec<(f32, Vec2, Vec2, i32, f32)> = Vec::new();
    let mut flashes: Vec<Vec2> = Vec::new();

    for step in 0..27 {
        let elapsed = step as f32 * dt;
        step_app(
            &mut app,
            PlayerInput {
                fire_just_pressed: step == 0,
                fire_held: true,
                ..Default::default()
            },
        );
        for ev in app.world_mut().resource_mut::<Messages<VfxEvent>>().drain() {
            if let VfxEvent::MuzzleFlash { pos, .. } = ev {
                flashes.push(pos);
            }
        }
        let mut q = app
            .world_mut()
            .query_filtered::<(Entity, &Bullet, &Transform), Without<StrikeBox>>();
        for (e, b, tf) in q.iter(app.world()) {
            if seen.insert(e) {
                // `update_bullets` steps newly spawned rounds once in the same frame.
                let spawn_pos = tf.translation.truncate() - b.vel * dt;
                shots.push((elapsed, spawn_pos, b.vel, b.def.damage, b.def.life));
            }
        }
    }

    assert!(
        shots.len() >= 4,
        "holding Fire for 0.45 s at fireRate 0.1 s must fire at least 4 shots, got {}",
        shots.len()
    );
    let four = &shots[..4];
    let x_offsets: Vec<f32> = four.iter().map(|s| s.1.x - hero_feet.x).collect();
    let phase_a = [5.5_f32, 16.5, 5.5, 16.5];
    let phase_b = [16.5_f32, 5.5, 16.5, 5.5];
    let matches_a = x_offsets
        .iter()
        .zip(phase_a)
        .all(|(got, exp)| (got - exp).abs() < 0.25);
    let matches_b = x_offsets
        .iter()
        .zip(phase_b)
        .all(|(got, exp)| (got - exp).abs() < 0.25);
    assert!(
        matches_a || matches_b,
        "four shots must alternate muzzle X offsets 5.5 and 16.5 (got {x_offsets:?}, BroneyRoss.cs:22)"
    );
    for (idx, (_, spawn_pos, vel, dmg, life)) in four.iter().enumerate() {
        assert!(
            ((spawn_pos.y - hero_feet.y) - 9.5).abs() < 0.25,
            "shot {idx} muzzle Y offset must be 9.5, got {} (BroneyRoss.cs:22)",
            spawn_pos.y - hero_feet.y
        );
        assert!(
            (vel.length() - 450.0).abs() <= 1.0,
            "shot {idx} speed must be 450 px/s (±1), got {} (BroneyRoss.cs:37)",
            vel.length()
        );
        let angle = vel.y.atan2(vel.x.abs());
        assert!(
            (-0.055..=0.155).contains(&angle),
            "shot {idx} spray angle must lie in [-0.05, +0.15] rad, got {angle} (BroneyRoss.cs:37)"
        );
        assert_eq!(
            *dmg, 2,
            "Broney Ross primary bullet prefab damage must be 2"
        );
        assert!(
            (*life - 0.22).abs() < 0.01,
            "Broney Ross primary bullet prefab life must be 0.22 s, got {life}"
        );
    }
    for i in 1..4 {
        let gap = four[i].0 - four[i - 1].0;
        assert!(
            (gap - 0.1).abs() <= 0.02,
            "shots {} and {} must be 0.1 s apart, got {gap:.4} s (BroneyRoss prefab fireRate=0.1)",
            i - 1,
            i
        );
    }
    assert!(
        flashes.len() >= 4,
        "every shot must emit a MuzzleFlash VFX (got {}, BroneyRoss.cs:46)",
        flashes.len()
    );
}

#[test]
fn broney_ross_throws_three_stickies_one_by_one() {
    use std::collections::HashSet;

    let mut app = bro_app(41);
    run_for(&mut app, 0.1, PlayerInput::default());
    let start_ammo = player_ammo(&mut app);
    assert_eq!(start_ammo, 3);

    let dt = 1.0_f32 / 60.0;
    let mut seen: HashSet<Entity> = HashSet::new();
    let mut throws: Vec<(f32, Vec2, u8)> = Vec::new();

    for step in 0..45 {
        let elapsed = step as f32 * dt;
        step_app(
            &mut app,
            PlayerInput {
                special_just_pressed: step == 0,
                ..Default::default()
            },
        );
        let ammo_now = player_ammo(&mut app);
        let mut q = app.world_mut().query::<(Entity, &Grenade)>();
        for (e, g) in q.iter(app.world()) {
            if seen.insert(e) {
                // `update_grenades` applies one step of Shrapnel gravity (500 px/s^2) in the same frame.
                let launch_vel = Vec2::new(g.vel.x, g.vel.y + 500.0 * dt);
                throws.push((elapsed, launch_vel, ammo_now));
            }
        }
    }

    assert_eq!(
        throws.len(),
        3,
        "Broney Ross special must throw 3 sticky grenades one by one (BroneyRoss.cs:104-150), got {}",
        throws.len()
    );

    let expected_vels = [
        Vec2::new(115.0, 105.0),
        Vec2::new(160.0, 130.0),
        Vec2::new(200.0, 155.0),
    ];
    for (i, ((_, vel, ammo), exp)) in throws.iter().zip(expected_vels).enumerate() {
        assert!(
            (vel.x - exp.x).abs() <= 1.0 && (vel.y - exp.y).abs() <= 1.0,
            "throw {i} velocity must be {exp:?}, got {vel:?} (BroneyRoss.cs:104-116)"
        );
        if i < 2 {
            assert_eq!(
                *ammo, start_ammo,
                "ammo must not drop on throw {i} (BroneyRoss.cs:96-99)"
            );
        } else {
            assert_eq!(
                *ammo,
                start_ammo - 1,
                "ammo must drop by 1 on the third throw (BroneyRoss.cs:96-99)"
            );
        }
    }
    for i in 1..3 {
        let gap = throws[i].0 - throws[i - 1].0;
        assert!(
            gap >= 0.09,
            "throws {} and {} must be at least 0.09 s apart (3 frames @ 0.0334 s), got {gap:.4} s (BroneyRoss.cs:143-151)",
            i - 1,
            i
        );
    }
}

#[test]
fn broney_ross_stickies_explode_in_sequence() {
    use std::collections::HashMap;

    let mut app = bro_app(41);
    // Indestructible steel wall (`raw = 13`) at col 5 (left face x = 72) right in front of Broney Ross (x = 48).
    {
        let mut grid = app.world_mut().resource_mut::<TerrainGrid>();
        for row in &mut grid.cells[1..=8] {
            row[5] = 13;
        }
    }
    let terrain_hp = TerrainHealth::from_grid(app.world().resource::<TerrainGrid>());
    app.insert_resource(terrain_hp);
    run_for(&mut app, 0.1, PlayerInput::default());

    let dt = 1.0_f32 / 60.0;
    let mut spawn_order: Vec<Entity> = Vec::new();
    let mut stick_times: HashMap<Entity, f32> = HashMap::new();
    let mut boom_times: Vec<f32> = Vec::new();

    for step in 0..160 {
        let elapsed = step as f32 * dt;
        step_app(
            &mut app,
            PlayerInput {
                special_just_pressed: step == 0,
                ..Default::default()
            },
        );
        let mut q = app.world_mut().query::<(Entity, &Grenade)>();
        for (e, g) in q.iter(app.world()) {
            if !spawn_order.contains(&e) {
                spawn_order.push(e);
            }
            if g.stuck {
                stick_times.entry(e).or_insert(elapsed);
            }
        }
        for boom in app
            .world_mut()
            .resource_mut::<Messages<Explosion>>()
            .drain()
        {
            if boom.damage == 25 && (boom.radius - 48.0).abs() < 1e-2 {
                boom_times.push(elapsed);
            }
        }
    }

    assert_eq!(spawn_order.len(), 3, "must spawn 3 sticky grenades");
    assert_eq!(
        stick_times.len(),
        3,
        "all 3 sticky grenades must stick to the wall (got {stick_times:?})"
    );
    assert_eq!(
        boom_times.len(),
        3,
        "all 3 sticky grenades must emit damage=25, range=48 Explosion messages (got {boom_times:?})"
    );

    let fuses: Vec<f32> = spawn_order
        .iter()
        .enumerate()
        .map(|(i, e)| boom_times[i] - stick_times[e])
        .collect();
    for (i, (&fuse, exp)) in fuses.iter().zip([1.00_f32, 1.25, 1.50]).enumerate() {
        assert!(
            (fuse - exp).abs() <= 0.1,
            "sticky {i} fuse from stick must be {exp:.2} s (±0.1 s), got {fuse:.3} s (GrenadeSticky.cs:31-34)"
        );
    }
    let gap01 = fuses[1] - fuses[0];
    let gap12 = fuses[2] - fuses[1];
    assert!(
        (gap01 - 0.25).abs() <= 0.1 && (gap12 - 0.25).abs() <= 0.1,
        "stick-corrected explosion gaps must be 0.25 s (±0.1 s), got gap01={gap01:.3} s, gap12={gap12:.3} s (GrenadeSticky.cs:31-34)"
    );

    // Also verify a sticky attaching to a living Mook panics it (`GrenadeSticky.cs:145-156`).
    let mut mook_app = bro_app(41);
    run_for(&mut mook_app, 0.1, PlayerInput::default());
    let (feet, _, _) = player_state(&mut mook_app);
    let mook_gun = mook_app.world_mut().spawn_empty().id();
    let mook_entity = mook_app
        .world_mut()
        .spawn((
            crate::doodads::Mook {
                vel: Vec2::ZERO,
                facing: -1.0,
                grounded: true,
                frame: 0,
                frame_counter: 0.0,
                gun_frame: 0,
                fire_timer: 2.0,
                fire_anim: 0.0,
                alive: true,
                home_x: feet.x + 28.0,
                patrol_dir: -1.0,
                gun: mook_gun,
                stun: 0.0,
            },
            crate::doodads::MookExtra {
                hp: 3,
                ..Default::default()
            },
            Sprite::default(),
            Transform::from_xyz(feet.x + 28.0, feet.y + SPRITE_OFFSET_Y, Z_PLAYER),
        ))
        .id();
    step_app(
        &mut mook_app,
        PlayerInput {
            special_just_pressed: true,
            ..Default::default()
        },
    );
    let mut panicked = false;
    for _ in 0..40 {
        step_app(&mut mook_app, PlayerInput::default());
        if let Some(ex) = mook_app
            .world()
            .get::<crate::doodads::MookExtra>(mook_entity)
            && ex.panic > 0.0
        {
            panicked = true;
            break;
        }
    }
    assert!(
        panicked,
        "Mook stuck by GrenadeSticky must panic (GrenadeSticky.cs:145-156)"
    );
}

#[test]
fn lee_broxmas_throws_three_knives_in_sequence() {
    use std::collections::HashSet;

    // 1) One Fire press throws 3 knives in sequence at vx = 270, vy in a
    //    rotation of (+20, 0, -20), spaced at least 0.05 s apart (`LeeBroxmas.cs:32-91`).
    let mut app = bro_app(42);
    run_for(&mut app, 0.05, PlayerInput::default());

    let dt = 1.0_f32 / 60.0;
    let mut seen: HashSet<Entity> = HashSet::new();
    let mut throws: Vec<(f32, Vec2)> = Vec::new();
    for step in 0..30 {
        let elapsed = step as f32 * dt;
        step_app(
            &mut app,
            PlayerInput {
                fire_held: step == 0,
                fire_just_pressed: step == 0,
                ..Default::default()
            },
        );
        let mut q = app.world_mut().query::<(Entity, &Bullet)>();
        for (e, b) in q.iter(app.world()) {
            if seen.insert(e) {
                throws.push((elapsed, b.vel));
            }
        }
    }

    assert_eq!(
        throws.len(),
        3,
        "one Fire press must throw 3 knives in sequence (LeeBroxmas.cs:32-91), got {}",
        throws.len()
    );
    for (i, &(_, vel)) in throws.iter().enumerate() {
        assert!(
            (vel.x - 270.0).abs() <= 1.0,
            "knife {i} vx must be 270 (LeeBroxmas.cs:15, 83), got {}",
            vel.x
        );
    }
    let vys: Vec<i32> = throws.iter().map(|(_, v)| v.y.round() as i32).collect();
    let valid_rotations = [[20, 0, -20], [0, -20, 20], [-20, 20, 0]];
    assert!(
        valid_rotations
            .iter()
            .any(|r| r.as_slice() == vys.as_slice()),
        "3-knife sequence vy must be a rotation of [20, 0, -20] (LeeBroxmas.cs:55-67), got {vys:?}"
    );
    for i in 1..3 {
        let gap = throws[i].0 - throws[i - 1].0;
        assert!(
            gap >= 0.05,
            "knives {} and {} must be at least 0.05 s apart (LeeBroxmas.cs:76-89), got {gap:.4} s",
            i - 1,
            i
        );
    }

    // 2) Holding Fire must delay the next series by at least 0.42 s (`LeeBroxmas.cs:36-39`).
    let mut hold_app = bro_app(42);
    run_for(&mut hold_app, 0.05, PlayerInput::default());
    let mut seen_hold: HashSet<Entity> = HashSet::new();
    let mut series_times: Vec<f32> = Vec::new();
    for step in 0..60 {
        let elapsed = step as f32 * dt;
        step_app(
            &mut hold_app,
            PlayerInput {
                fire_held: true,
                fire_just_pressed: step == 0,
                ..Default::default()
            },
        );
        let mut q = hold_app.world_mut().query::<(Entity, &Bullet)>();
        for (e, _) in q.iter(hold_app.world()) {
            if seen_hold.insert(e) {
                series_times.push(elapsed);
            }
        }
    }
    assert!(
        series_times.len() >= 6,
        "holding Fire for 1.0 s must produce at least two 3-knife series, got {} knives",
        series_times.len()
    );
    let next_series_gap = series_times[3] - series_times[0];
    assert!(
        next_series_gap >= 0.42,
        "second 3-knife series must start no earlier than 0.42 s after first (LeeBroxmas.cs:36-39), got {next_series_gap:.4} s"
    );
}

#[test]
fn lee_broxmas_spray_throws_fifteen_knives() {
    use std::collections::HashSet;

    let mut app = bro_app(42);
    // Jump into the air so we verify the spray suspends Lee Broxmas mid-air (`LeeBroxmas.cs:325-336`).
    run_for(
        &mut app,
        0.20,
        PlayerInput {
            jump_held: true,
            jump_just_pressed: true,
            jump_button_just_pressed: true,
            ..Default::default()
        },
    );
    let (start_pos, _, grounded) = player_state(&mut app);
    assert!(
        !grounded,
        "Lee Broxmas must be airborne before starting spray"
    );
    let start_ammo = player_ammo(&mut app);

    let mut seen: HashSet<Entity> = HashSet::new();
    let mut knives: Vec<Vec2> = Vec::new();
    let mut max_drift: f32 = 0.0;

    for step in 0..45 {
        step_app(
            &mut app,
            PlayerInput {
                special_just_pressed: step == 0,
                move_x: if step > 0 { 1.0 } else { 0.0 },
                ..Default::default()
            },
        );
        let spraying = app
            .world_mut()
            .query::<&Player>()
            .single(app.world())
            .unwrap()
            .using_special;
        if spraying {
            let (pos_now, _, _) = player_state(&mut app);
            max_drift = max_drift.max(pos_now.distance(start_pos));
        }
        let mut q = app.world_mut().query::<(Entity, &Bullet)>();
        for (e, b) in q.iter(app.world()) {
            if b.def.class == "BroxmasSpecialKnife" && seen.insert(e) {
                knives.push(b.vel);
            }
        }
    }

    assert_eq!(
        knives.len(),
        15,
        "Lee Broxmas spray must throw exactly 15 BroxmasSpecialKnife bullets (5 passes x 3, LeeBroxmas.cs:115-173), got {}",
        knives.len()
    );
    for (i, &vel) in knives.iter().enumerate() {
        assert!(
            vel.x > 0.0 && vel.y > 0.0,
            "spray knife {i} must launch with vx > 0 and vy > 0 (LeeBroxmas.cs:338-351), got {vel:?}"
        );
    }
    assert!(
        max_drift <= 1.0,
        "hero must remain frozen in place in the air during spray (tolerance 1 px, LeeBroxmas.cs:325-336), drifted {max_drift:.3} px"
    );
    assert_eq!(
        player_ammo(&mut app),
        start_ammo - 1,
        "special ammo must drop by 1 at end of spray (LeeBroxmas.cs:161-172, 272-280)"
    );
}

#[test]
fn lee_broxmas_death_stops_the_spray() {
    use std::collections::HashSet;

    let mut app = bro_app(42);
    run_for(&mut app, 0.05, PlayerInput::default());
    let start_ammo = player_ammo(&mut app);
    let pe = app
        .world_mut()
        .query_filtered::<Entity, With<Player>>()
        .single(app.world())
        .unwrap();

    let mut seen: HashSet<Entity> = HashSet::new();
    // Start spray and run for 0.20 s (12 frames @ 60 fps), then kill Lee Broxmas.
    for step in 0..12 {
        step_app(
            &mut app,
            PlayerInput {
                special_just_pressed: step == 0,
                ..Default::default()
            },
        );
        let mut q = app.world_mut().query::<(Entity, &Bullet)>();
        for (e, b) in q.iter(app.world()) {
            if b.def.class == "BroxmasSpecialKnife" {
                seen.insert(e);
            }
        }
    }

    let count_at_death = seen.len();
    assert_eq!(
        player_ammo(&mut app),
        start_ammo,
        "ammo must not drop until spray finishes or is stopped by death (LeeBroxmas.cs:161-172, 272-280)"
    );

    app.world_mut().get_mut::<PlayerLife>(pe).unwrap().dead = true;
    for _ in 0..35 {
        step_app(&mut app, PlayerInput::default());
        let mut q = app.world_mut().query::<(Entity, &Bullet)>();
        for (e, b) in q.iter(app.world()) {
            if b.def.class == "BroxmasSpecialKnife" {
                seen.insert(e);
            }
        }
    }

    assert_eq!(
        seen.len(),
        count_at_death,
        "no additional spray knives may spawn after death (LeeBroxmas.cs:272-293)"
    );
    assert!(
        !seen.is_empty() && seen.len() < 15,
        "death after 0.2 s must stop the spray before all 15 knives are thrown (LeeBroxmas.cs:272-293), got {}",
        seen.len()
    );
    assert_eq!(
        player_ammo(&mut app),
        start_ammo - 1,
        "death during spray must still spend 1 special ammo (LeeBroxmas.cs:272-293)"
    );
}

#[test]
fn broffy_stake_leaves_on_gun_frame_three() {
    let mut app = bro_app(39);
    run_for(&mut app, 0.05, PlayerInput::default());

    // Single Fire press: `UseFire` sets `gunFrame = 7`; stake spawns on `gunFrame == 3`
    // (`Broffy.cs:12-37`), so none exists at 0.10 s and one exists at 0.17 s.
    step_app(
        &mut app,
        PlayerInput {
            fire_held: true,
            fire_just_pressed: true,
            ..Default::default()
        },
    );
    run_for(&mut app, 0.10 - (1.0 / 60.0), PlayerInput::default());
    let at_010 = bullets(&mut app);
    assert!(
        at_010.is_empty(),
        "Broffy must not spawn a stake by 0.10 s (gunFrame still > 3, Broffy.cs:17-37), got {}",
        at_010.len()
    );

    run_for(&mut app, 0.07, PlayerInput::default());
    let at_017 = bullets(&mut app);
    assert_eq!(
        at_017.len(),
        1,
        "Broffy must spawn exactly one stake by 0.17 s (gunFrame == 3, Broffy.cs:29-36), got {}",
        at_017.len()
    );
    let (stake, _) = &at_017[0];
    assert!(
        (stake.vel.x - 400.0).abs() <= 1.0,
        "Broffy stake vx must be 400 * dir (Broffy.cs:9), got {}",
        stake.vel.x
    );
    assert!(
        stake.vel.y.abs() <= 8.0,
        "Broffy stake vy must be within ±8 (Broffy.cs:9), got {}",
        stake.vel.y
    );
    assert_eq!(
        stake.def.damage, 7,
        "Broffy stake prefab damage must be 7 (Broffy.prefab projectile)"
    );
}

#[test]
fn broffy_dashing_knife_kicks_and_standing_knife_does_not() {
    // 1) Standing knife kills a 1-HP Mook with zero corpse launch velocity (`Broffy.cs:49-58`).
    let mut stand_app = bro_app(39);
    stand_app.insert_resource(crate::doodads::DoodadSprites::default());
    run_for(&mut stand_app, 0.05, PlayerInput::default());
    let stand_pos = player_state(&mut stand_app).0;
    spawn_mook(&mut stand_app, stand_pos + Vec2::new(14.0, 0.0), 1);

    step_app(
        &mut stand_app,
        PlayerInput {
            melee_just_pressed: true,
            ..Default::default()
        },
    );
    run_for(&mut stand_app, 0.40, PlayerInput::default());

    let stand_corpses: Vec<Vec2> = stand_app
        .world_mut()
        .query::<&crate::doodads::MookCorpse>()
        .iter(stand_app.world())
        .map(|c| c.vel)
        .collect();
    assert_eq!(
        stand_corpses.len(),
        1,
        "standing Broffy knife must kill the Mook in front (Broffy.cs:58)"
    );
    assert_eq!(
        stand_corpses[0],
        Vec2::ZERO,
        "standing Broffy knife must launch the corpse with zero velocity (Broffy.cs:49-58), got {:?}",
        stand_corpses[0]
    );

    // 2) Standing knife deals 4 damage to a heavy Mook (`Broffy.cs:58`).
    let mut stand_heavy = bro_app(39);
    run_for(&mut stand_heavy, 0.05, PlayerInput::default());
    let pos_sh = player_state(&mut stand_heavy).0;
    let heavy_s = spawn_mook(&mut stand_heavy, pos_sh + Vec2::new(14.0, 0.0), 8);
    stand_heavy
        .world_mut()
        .get_mut::<crate::doodads::MookExtra>(heavy_s)
        .unwrap()
        .kind = crate::doodads::MookKind::BigGuy;

    step_app(
        &mut stand_heavy,
        PlayerInput {
            melee_just_pressed: true,
            ..Default::default()
        },
    );
    run_for(&mut stand_heavy, 0.40, PlayerInput::default());
    assert_eq!(
        stand_heavy
            .world()
            .get::<crate::doodads::MookExtra>(heavy_s)
            .unwrap()
            .hp,
        4,
        "standing Broffy knife must deal exactly 4 damage to a heavy Mook (Broffy.cs:58)"
    );

    // 3) Dashing knife kills a 1-HP Mook and kicks its corpse with vx > 250, vy > 200 (`Broffy.cs:52-58`).
    let mut dash_app = bro_app(39);
    dash_app.insert_resource(crate::doodads::DoodadSprites::default());
    run_for(&mut dash_app, 0.05, PlayerInput::default());
    let dash_pos = player_state(&mut dash_app).0;
    spawn_mook(&mut dash_app, dash_pos + Vec2::new(28.0, 0.0), 1);

    step_app(
        &mut dash_app,
        PlayerInput {
            move_x: 1.0,
            melee_just_pressed: true,
            ..Default::default()
        },
    );
    run_for(&mut dash_app, 0.45, PlayerInput::default());

    let dash_corpses: Vec<Vec2> = dash_app
        .world_mut()
        .query::<&crate::doodads::MookCorpse>()
        .iter(dash_app.world())
        .map(|c| c.vel)
        .collect();
    assert_eq!(
        dash_corpses.len(),
        1,
        "dashing Broffy knife must kill the Mook ahead (Broffy.cs:58)"
    );
    assert!(
        dash_corpses[0].x > 250.0 && dash_corpses[0].y > 200.0,
        "dashing Broffy knife must kick the corpse with vx > 250 and vy > 200 (300, 240, Broffy.cs:52-58), got {:?}",
        dash_corpses[0]
    );

    // 4) Dashing knife deals 4 damage to a heavy Mook (`Broffy.cs:58`).
    let mut dash_heavy = bro_app(39);
    run_for(&mut dash_heavy, 0.05, PlayerInput::default());
    let pos_dh = player_state(&mut dash_heavy).0;
    let heavy_d = spawn_mook(&mut dash_heavy, pos_dh + Vec2::new(28.0, 0.0), 8);
    dash_heavy
        .world_mut()
        .get_mut::<crate::doodads::MookExtra>(heavy_d)
        .unwrap()
        .kind = crate::doodads::MookKind::BigGuy;

    step_app(
        &mut dash_heavy,
        PlayerInput {
            move_x: 1.0,
            melee_just_pressed: true,
            ..Default::default()
        },
    );
    run_for(&mut dash_heavy, 0.45, PlayerInput::default());
    assert_eq!(
        dash_heavy
            .world()
            .get::<crate::doodads::MookExtra>(heavy_d)
            .unwrap()
            .hp,
        4,
        "dashing Broffy knife must deal exactly 4 damage to a heavy Mook (Broffy.cs:58)"
    );
}

#[test]
fn broffy_holy_water_brings_the_hero_back() {
    // 1) Inside puddle: ammo -1, Mook keeps its HP, killed Broffy stands after 0.8 s with same lives.
    let mut app = bro_app(39);
    attach_life_system(&mut app, 2);
    run_for(&mut app, 0.05, PlayerInput::default());
    let start_pos = player_state(&mut app).0;
    let start_ammo = player_ammo(&mut app);
    let mook_e = spawn_mook(&mut app, start_pos + Vec2::new(16.0, 0.0), 5);

    // Duck-throw drops the holy water vial right at Broffy's feet (`Broffy.cs:182-185`).
    step_app(
        &mut app,
        PlayerInput {
            move_y: -1.0,
            special_just_pressed: true,
            ..Default::default()
        },
    );
    run_for(
        &mut app,
        0.55,
        PlayerInput {
            move_y: -1.0,
            ..Default::default()
        },
    );
    assert_eq!(
        player_ammo(&mut app),
        start_ammo - 1,
        "throwing holy water must spend 1 special ammo (Broffy.cs:178)"
    );
    assert_eq!(
        app.world()
            .get::<crate::doodads::MookExtra>(mook_e)
            .unwrap()
            .hp,
        5,
        "normal Mook standing in holy water puddle must keep all its HP (HolyWaterExplosion.cs:37)"
    );

    let pe = app
        .world_mut()
        .query_filtered::<Entity, With<Player>>()
        .single(app.world())
        .unwrap();
    {
        let mut life = app.world_mut().get_mut::<PlayerLife>(pe).unwrap();
        life.dead = true;
        life.timer = 1.8;
        life.hit_applied = false;
    }
    run_for(&mut app, 0.80, PlayerInput::default());
    assert!(
        !app.world().get::<PlayerLife>(pe).unwrap().dead,
        "Broffy killed inside holy water puddle must stand back up after 0.8 s (TestVanDammeAnim.cs:9768-9771)"
    );
    assert_eq!(
        app.world().resource::<PlayerLives>().0,
        2,
        "holy water revive must keep the same number of lives (BroBase.cs:1653-1660)"
    );

    // 2) Killed 100+ px away from the puddle: loses one life.
    let mut far_app = bro_app(39);
    attach_life_system(&mut far_app, 2);
    run_for(&mut far_app, 0.05, PlayerInput::default());
    step_app(
        &mut far_app,
        PlayerInput {
            special_just_pressed: true,
            ..Default::default()
        },
    );
    run_for(&mut far_app, 1.0, PlayerInput::default());
    let hero_x = player_state(&mut far_app).0.x;
    let puddle_x = far_app
        .world_mut()
        .query::<&FlameWallExplosion>()
        .iter(far_app.world())
        .next()
        .expect("standing holy water throw must spawn a FlameWallExplosion puddle")
        .origin
        .x;
    assert!(
        (puddle_x - hero_x).abs() >= 100.0,
        "standing throw puddle must land at least 100 px away from Broffy, got {:.1} px",
        (puddle_x - hero_x).abs()
    );
    let pe_far = far_app
        .world_mut()
        .query_filtered::<Entity, With<Player>>()
        .single(far_app.world())
        .unwrap();
    {
        let mut life = far_app.world_mut().get_mut::<PlayerLife>(pe_far).unwrap();
        life.dead = true;
        life.timer = 1.8;
        life.hit_applied = false;
    }
    run_for(&mut far_app, 0.80, PlayerInput::default());
    assert_eq!(
        far_app.world().resource::<PlayerLives>().0,
        1,
        "Broffy killed 100+ px away from the holy water puddle must lose one life"
    );
}

#[test]
fn brodator_spear_changes_prefab_at_half_a_second() {
    // 1) Hold Fire for 0.4 s (< 0.5 s): no spear leaves while held; release
    //    throws uncharged spear at 400 px/s, damage 5, 1 penetration (`Predabro.cs:156-195`).
    let mut short_app = bro_app(26);
    run_for(&mut short_app, 0.05, PlayerInput::default());
    let hold_steps = (0.40_f32 * 60.0).round() as usize;
    for i in 0..hold_steps {
        step_app(
            &mut short_app,
            PlayerInput {
                fire_held: true,
                fire_just_pressed: i == 0,
                ..Default::default()
            },
        );
        assert!(
            bullets(&mut short_app).is_empty(),
            "no spear may leave while Fire is held (Predabro.cs:156-171)"
        );
    }
    step_app(&mut short_app, PlayerInput::default());
    let short_shots = bullets(&mut short_app);
    assert_eq!(
        short_shots.len(),
        1,
        "releasing Fire after 0.4 s must throw 1 uncharged spear"
    );
    let (short_b, _) = &short_shots[0];
    assert!(
        (short_b.vel.x - 400.0).abs() < 1.0,
        "uncharged Brodator spear must fly at 400 px/s (Predabro.cs:173), got {}",
        short_b.vel.x
    );
    assert_eq!(
        short_b.def.damage, 5,
        "uncharged Brodator spear must deal 5 damage (PredabroSpear prefab)"
    );
    assert_eq!(
        short_b.pierce_left, 1,
        "uncharged Brodator spear must have 1 penetration (PredabroSpear prefab)"
    );

    // 2) Hold Fire for 0.6 s (>= 0.5 s): no spear leaves while held; release
    //    throws charged spear at 664 px/s, damage 13, 4 penetrations (`Predabro.cs:193`).
    let mut long_app = bro_app(26);
    run_for(&mut long_app, 0.05, PlayerInput::default());
    let long_steps = (0.60_f32 * 60.0).round() as usize;
    for i in 0..long_steps {
        step_app(
            &mut long_app,
            PlayerInput {
                fire_held: true,
                fire_just_pressed: i == 0,
                ..Default::default()
            },
        );
        assert!(
            bullets(&mut long_app).is_empty(),
            "no spear may leave while Fire is held (Predabro.cs:156-171)"
        );
    }
    step_app(&mut long_app, PlayerInput::default());
    let long_shots = bullets(&mut long_app);
    assert_eq!(
        long_shots.len(),
        1,
        "releasing Fire after 0.6 s must throw 1 charged spear"
    );
    let (long_b, _) = &long_shots[0];
    assert!(
        (long_b.vel.x - 664.0).abs() < 1.0,
        "charged Brodator spear must fly at 664 px/s (400 * 1.66, Predabro.cs:193), got {}",
        long_b.vel.x
    );
    assert_eq!(
        long_b.def.damage, 13,
        "charged Brodator spear must deal 13 damage (chargedSpearProectilePrefab)"
    );
    assert_eq!(
        long_b.pierce_left, 4,
        "charged Brodator spear must have pierce_left == 4 (chargedSpearProectilePrefab)"
    );
}

#[test]
fn brodator_cannon_locks_and_kills_and_refunds_without_target() {
    // 1) Mook at 120 px in front dies within 2 s, one behind survives, ammo stays 1.
    let mut app = bro_app(26);
    run_for(&mut app, 0.05, PlayerInput::default());
    let hero_pos = player_state(&mut app).0;
    assert_eq!(
        player_ammo(&mut app),
        2,
        "Predabro starts with 2 special ammo"
    );
    let front_mook = spawn_mook(&mut app, hero_pos + Vec2::new(120.0, 0.0), 1);
    let back_mook = spawn_mook(&mut app, hero_pos - Vec2::new(32.0, 0.0), 1);

    step_app(
        &mut app,
        PlayerInput {
            special_just_pressed: true,
            ..Default::default()
        },
    );
    assert!(
        buffs(&app).hides_player(),
        "hides_player() must be true while Brodator stealth scan runs (Predabro.cs:198-201)"
    );

    let mut saw_hidden_mid_scan = false;
    let mut front_died = false;
    for i in 0..120 {
        step_app(&mut app, PlayerInput::default());
        if i == 20 && buffs(&app).hides_player() {
            saw_hidden_mid_scan = true;
        }
        if app.world().get_entity(front_mook).is_err()
            || app
                .world()
                .get::<crate::doodads::Mook>(front_mook)
                .is_none_or(|m| !m.alive)
        {
            front_died = true;
        }
    }
    assert!(
        saw_hidden_mid_scan,
        "hides_player() must stay true while the radar scan is running"
    );
    assert!(
        front_died,
        "shoulder cannon must lock on and kill the Mook 120 px in front within 2 s (Predabro.cs:350-436)"
    );
    assert!(
        app.world()
            .get::<crate::doodads::Mook>(back_mook)
            .is_some_and(|m| m.alive),
        "Mook behind Brodator must survive the shoulder cannon scan (Predabro.cs:544-549)"
    );
    // Let the scan finish (pulse_timer > 1.3 once target is gone => ~1.45 s total).
    run_for(&mut app, 2.0, PlayerInput::default());
    assert!(
        !buffs(&app).hides_player(),
        "hides_player() must clear once the scan ends (Predabro.cs:223-242)"
    );
    assert_eq!(
        player_ammo(&mut app),
        1,
        "ammo must remain 1 after targeting a Mook (Predabro.cs:239-241)"
    );

    // 2) Empty level: ammo is refunded back to 2 after 1.6 s (pulse_timer > 1.3 at 0.9/s => 1.44 s).
    let mut empty_app = bro_app(26);
    run_for(&mut empty_app, 0.05, PlayerInput::default());
    assert_eq!(player_ammo(&mut empty_app), 2);
    step_app(
        &mut empty_app,
        PlayerInput {
            special_just_pressed: true,
            ..Default::default()
        },
    );
    assert_eq!(player_ammo(&mut empty_app), 1);
    assert!(
        buffs(&empty_app).hides_player(),
        "hides_player() must be true while scanning an empty level"
    );
    run_for(&mut empty_app, 1.6, PlayerInput::default());
    assert_eq!(
        player_ammo(&mut empty_app),
        2,
        "ammo must be refunded to 2 after 1.6 s with no target (Predabro.cs:239-241, 456-459)"
    );
    assert!(
        !buffs(&empty_app).hides_player(),
        "stealth must end once empty scan finishes"
    );
}

#[test]
fn brodator_self_destructs_after_death() {
    // 1) Killed, then Fire after 2 beeps (~1.9 s): emits visual explosion radius 100,
    //    carves terrain at `MapController.DamageGround` radius `100 * 0.5 = 50` (not 100),
    //    and kills units within `(150, 133)` (`Predabro.cs:609-664`).
    let mut app1 = bro_app(26);
    attach_life_system(&mut app1, 2);
    run_for(&mut app1, 0.05, PlayerInput::default());
    let (hero_pos, _, _) = player_state(&mut app1);
    let far_mook = spawn_mook(&mut app1, hero_pos + Vec2::new(100.0, 0.0), 1);
    let pe1 = app1
        .world_mut()
        .query_filtered::<Entity, With<Player>>()
        .single(app1.world())
        .unwrap();
    {
        let mut life = app1.world_mut().get_mut::<PlayerLife>(pe1).unwrap();
        life.dead = true;
        life.timer = 1.8;
        life.hit_applied = false;
    }
    // Beep 1 at 1.0 s, beep 2 at 1.8 s.
    run_for(&mut app1, 1.9, PlayerInput::default());
    assert_eq!(
        app1.world().resource::<PlayerLives>().0,
        2,
        "no life must be lost while beeps <= 5 (Predabro.cs:629-632, 666-672)"
    );
    let _ = app1
        .world_mut()
        .resource_mut::<Messages<VfxEvent>>()
        .drain()
        .collect::<Vec<_>>();
    let _ = app1
        .world_mut()
        .resource_mut::<Messages<Explosion>>()
        .drain()
        .collect::<Vec<_>>();
    step_app(
        &mut app1,
        PlayerInput {
            fire_held: true,
            fire_just_pressed: true,
            ..Default::default()
        },
    );
    let vfx1: Vec<VfxEvent> = app1
        .world_mut()
        .resource_mut::<Messages<VfxEvent>>()
        .drain()
        .collect();
    assert!(
        vfx1.iter().any(
            |v| matches!(v, VfxEvent::Explosion { radius, .. } if (*radius - 100.0).abs() < 0.5)
        ),
        "pressing Fire after 2 beeps must emit VfxEvent::Explosion with radius 100 (Predabro.cs:609-660), got {vfx1:?}"
    );
    let dup_booms: Vec<Explosion> = app1
        .world_mut()
        .resource_mut::<Messages<Explosion>>()
        .drain()
        .collect();
    assert!(
        dup_booms.is_empty(),
        "self-destruct must not emit a duplicate terrain-carving Explosion message, got {dup_booms:?}"
    );
    {
        let grid = app1.world().resource::<TerrainGrid>();
        let hero_col = (hero_pos.x / TILE).round() as i32;
        assert!(
            !grid.is_solid(hero_col, 0),
            "floor directly under Brodator (<= 50 px) must be carved"
        );
        assert!(
            grid.is_solid(hero_col + 5, 0),
            "floor 80 px away (> 50 px half-range) must remain intact (MapController.cs:88)"
        );
    }
    assert!(
        app1.world().get_entity(far_mook).is_err()
            || app1
                .world()
                .get::<crate::doodads::Mook>(far_mook)
                .is_none_or(|m| !m.alive),
        "Mook 100 px away (within 150x133 strike) must be killed by self-destruct"
    );

    // 2) Without Fire: no life lost while beeps <= 5 (~3.2 s), explodes at beep 7 (~3.7 s).
    let mut app2 = bro_app(26);
    attach_life_system(&mut app2, 2);
    run_for(&mut app2, 0.05, PlayerInput::default());
    let pe2 = app2
        .world_mut()
        .query_filtered::<Entity, With<Player>>()
        .single(app2.world())
        .unwrap();
    {
        let mut life = app2.world_mut().get_mut::<PlayerLife>(pe2).unwrap();
        life.dead = true;
        life.timer = 1.8;
        life.hit_applied = false;
    }
    let mut early_boom = false;
    let mut beep7_boom = false;
    let mut saw_beep5_alive = false;
    for _ in 0..260 {
        step_app(&mut app2, PlayerInput::default());
        let beeps = buffs(&app2).brodator.beeps;
        let vfx_ev: Vec<VfxEvent> = app2
            .world_mut()
            .resource_mut::<Messages<VfxEvent>>()
            .drain()
            .collect();
        let has_boom = vfx_ev.iter().any(
            |v| matches!(v, VfxEvent::Explosion { radius, .. } if (*radius - 100.0).abs() < 0.5),
        );
        if beeps <= 5 {
            assert_eq!(
                app2.world().resource::<PlayerLives>().0,
                2,
                "no life may be lost while beeps <= 5 (beeps={beeps}, Predabro.cs:629-632)"
            );
            if beeps == 5 {
                saw_beep5_alive = true;
            }
            if has_boom {
                early_boom = true;
            }
        } else if beeps == 6 && has_boom {
            early_boom = true;
        } else if beeps >= 7 && has_boom {
            beep7_boom = true;
        }
    }
    assert!(
        saw_beep5_alive,
        "countdown must reach beep 5 without losing a life"
    );
    assert!(
        !early_boom,
        "self-destruct without Fire must not explode before beep 7"
    );
    assert!(
        beep7_boom,
        "without Fire, Brodator must self-destruct with radius 100 at beep 7 (Predabro.cs:633-636)"
    );
}

#[test]
fn brofessional_matilda_wave_marks_then_executes() {
    let mut app = bro_app(29);
    // Walk right so a Mook at -60 px stays well inside the 20-cell test grid.
    run_for(
        &mut app,
        0.75,
        PlayerInput {
            move_x: 1.0,
            ..Default::default()
        },
    );
    run_for(&mut app, 0.25, PlayerInput::default());
    let (ppos, _, _) = player_state(&mut app);
    let ammo_before = player_ammo(&mut app);

    let mook_60 = spawn_mook(&mut app, Vec2::new(ppos.x + 60.0, 8.0), 1);
    let mook_120 = spawn_mook(&mut app, Vec2::new(ppos.x + 120.0, 8.0), 1);
    let mook_back = spawn_mook(&mut app, Vec2::new(ppos.x - 60.0, 8.0), 1);

    // Press Special to launch MatildaTargettingWave (`TheBrofessional.cs:49-105`).
    step_app(
        &mut app,
        PlayerInput {
            special_just_pressed: true,
            ..Default::default()
        },
    );
    // At 1.0 s after pressing Special: wave has marked both Mooks ahead, but
    // Matilda's sniper delay (`1.25 s ±30%`, `MatildaTarget.cs:19`) has not fired yet.
    run_for(&mut app, 1.0, PlayerInput::default());
    assert_eq!(
        player_ammo(&mut app),
        ammo_before - 1,
        "MatildaTargettingWave must spend 1 special ammo (TheBrofessional.cs:93)"
    );
    assert!(
        app.world()
            .get::<crate::doodads::Mook>(mook_60)
            .is_some_and(|m| m.alive),
        "Mook at +60 px must still be alive at 1.0 s before Matilda executes (MatildaTarget.cs:19)"
    );
    assert!(
        app.world()
            .get::<crate::doodads::Mook>(mook_120)
            .is_some_and(|m| m.alive),
        "Mook at +120 px must still be alive at 1.0 s before Matilda executes (MatildaTarget.cs:19)"
    );

    // By 4.0 s total, Matilda must have executed both forward Mooks while sparing the rear Mook.
    run_for(&mut app, 3.0, PlayerInput::default());
    assert!(
        app.world().get_entity(mook_60).is_err()
            || app
                .world()
                .get::<crate::doodads::Mook>(mook_60)
                .is_none_or(|m| !m.alive),
        "Mook at +60 px must be dead by 4.0 s after MatildaTargettingWave (MatildaTarget.cs:43)"
    );
    assert!(
        app.world().get_entity(mook_120).is_err()
            || app
                .world()
                .get::<crate::doodads::Mook>(mook_120)
                .is_none_or(|m| !m.alive),
        "Mook at +120 px must be dead by 4.0 s after MatildaTargettingWave (MatildaTarget.cs:43)"
    );
    assert!(
        app.world()
            .get::<crate::doodads::Mook>(mook_back)
            .is_some_and(|m| m.alive),
        "Mook at -60 px behind Brofessional must survive the rightward wave (TheBrofessional.cs:96)"
    );
}

#[test]
fn brofessional_teleports_behind_the_mook_and_stabs() {
    let mut app = bro_app(29);
    run_for(&mut app, 0.05, PlayerInput::default());
    let (start_pos, _, _) = player_state(&mut app);
    let mook_x = start_pos.x + 100.0;
    let mook = spawn_mook(&mut app, Vec2::new(mook_x, 8.0), 1);
    // Let resolve_doodad_hits populate StrikeHits.enemies.
    step_app(&mut app, PlayerInput::default());

    step_app(
        &mut app,
        PlayerInput {
            melee_just_pressed: true,
            ..Default::default()
        },
    );
    // Teleport out (9 * 0.025 = 0.225 s) + teleport in (5 * 0.033 = 0.165 s) + stab (~0.35 s).
    run_for(&mut app, 0.9, PlayerInput::default());

    let (end_pos, _, _) = player_state(&mut app);
    let facing = app
        .world_mut()
        .query::<&Player>()
        .single(app.world())
        .unwrap()
        .facing;
    assert!(
        (end_pos.x - (mook_x + 15.0)).abs() <= 2.0,
        "Brofessional must land at mook_x + 15 ({}) within tolerance 2, got {} (TheBrofessional.cs:378)",
        mook_x + 15.0,
        end_pos.x
    );
    assert!(
        facing < 0.0,
        "Brofessional must face left toward the Mook after teleporting behind it (TheBrofessional.cs:380)"
    );
    assert!(
        app.world().get_entity(mook).is_err()
            || app
                .world()
                .get::<crate::doodads::Mook>(mook)
                .is_none_or(|m| !m.alive),
        "Mook must die from Brofessional's post-teleport stab (TheBrofessional.cs:540)"
    );
}

#[test]
fn brofessional_teleport_does_not_pass_a_thick_wall() {
    // 1) 4-cell wall between hero (col 3, x=48) and Mook (col 11, x=176): blocked (`CanTeleportTo(..., 4)`).
    let mut blocked_app = bro_app(29);
    {
        let mut grid = blocked_app.world_mut().resource_mut::<TerrainGrid>();
        for row in &mut grid.cells[1..=4] {
            row[5..=8].fill(2);
        }
    }
    let mook_blocked = spawn_mook(&mut blocked_app, Vec2::new(176.0, 8.0), 1);
    run_for(&mut blocked_app, 0.05, PlayerInput::default());

    step_app(
        &mut blocked_app,
        PlayerInput {
            melee_just_pressed: true,
            ..Default::default()
        },
    );
    run_for(&mut blocked_app, 0.9, PlayerInput::default());

    let (pos_blocked, _, _) = player_state(&mut blocked_app);
    let wall_left_edge = 5.0 * TILE - TILE * 0.5; // 72.0
    assert!(
        pos_blocked.x < wall_left_edge,
        "4-cell wall must keep Brofessional on his side (x < {wall_left_edge}), got {} (TheBrofessional.cs:281)",
        pos_blocked.x
    );
    {
        let grid = blocked_app.world().resource::<TerrainGrid>();
        assert!(
            !crate::terrain::collides_solid_centered(
                grid,
                pos_blocked + Vec2::new(0.0, TERRAIN_HALF.y),
                TERRAIN_HALF,
            ),
            "Brofessional must never be left inside a solid cell (pos={pos_blocked:?})"
        );
    }
    assert!(
        blocked_app
            .world()
            .get::<crate::doodads::Mook>(mook_blocked)
            .is_some_and(|m| m.alive),
        "Mook behind a 4-cell wall must survive (TheBrofessional.cs:281)"
    );

    // 2) 3-cell wall between hero (col 3, x=48) and Mook (col 11, x=176): passes (`3 < 4`).
    let mut pass_app = bro_app(29);
    {
        let mut grid = pass_app.world_mut().resource_mut::<TerrainGrid>();
        for row in &mut grid.cells[1..=4] {
            row[5..=7].fill(2);
        }
    }
    let mook_pass = spawn_mook(&mut pass_app, Vec2::new(176.0, 8.0), 1);
    run_for(&mut pass_app, 0.05, PlayerInput::default());

    step_app(
        &mut pass_app,
        PlayerInput {
            melee_just_pressed: true,
            ..Default::default()
        },
    );
    run_for(&mut pass_app, 0.9, PlayerInput::default());

    let (pos_pass, _, _) = player_state(&mut pass_app);
    let wall_right_edge = 7.0 * TILE + TILE * 0.5; // 120.0
    assert!(
        pos_pass.x > wall_right_edge,
        "3-cell wall must allow Brofessional to pass through (x > {wall_right_edge}), got {} (TheBrofessional.cs:189-231)",
        pos_pass.x
    );
    {
        let grid = pass_app.world().resource::<TerrainGrid>();
        assert!(
            !crate::terrain::collides_solid_centered(
                grid,
                pos_pass + Vec2::new(0.0, TERRAIN_HALF.y),
                TERRAIN_HALF,
            ),
            "Brofessional must land outside solid cells after passing a 3-cell wall (pos={pos_pass:?})"
        );
    }
    assert!(
        pass_app.world().get_entity(mook_pass).is_err()
            || pass_app
                .world()
                .get::<crate::doodads::Mook>(mook_pass)
                .is_none_or(|m| !m.alive),
        "Mook behind a 3-cell wall must be killed by Brofessional's stab (TheBrofessional.cs:281, 540)"
    );
}

#[test]
fn cherry_fires_down_in_the_air_and_hovers() {
    use std::collections::HashSet;

    let mut app_fire = bro_app(22);
    let mut app_fall = bro_app(22);
    run_for(&mut app_fire, 0.05, PlayerInput::default());
    run_for(&mut app_fall, 0.05, PlayerInput::default());

    let jump = PlayerInput {
        jump_just_pressed: true,
        jump_button_just_pressed: true,
        jump_held: true,
        ..Default::default()
    };
    run_for(&mut app_fire, 0.24, jump);
    run_for(&mut app_fall, 0.24, jump);
    run_for(&mut app_fire, 0.06, PlayerInput::default());
    run_for(&mut app_fall, 0.06, PlayerInput::default());

    let (start_pos, _, _) = player_state(&mut app_fire);
    assert!(
        start_pos.y >= 48.0,
        "Cherry should start >= 40 px above the floor (Y=8), got {}",
        start_pos.y
    );

    let mut seen: HashSet<Entity> = HashSet::new();
    let mut bullet_vys: Vec<f32> = Vec::new();
    for i in 0..60 {
        step_app(
            &mut app_fire,
            PlayerInput {
                fire_held: true,
                fire_just_pressed: i == 0,
                ..Default::default()
            },
        );
        let mut q = app_fire
            .world_mut()
            .query_filtered::<(Entity, &Bullet), Without<StrikeBox>>();
        for (e, b) in q.iter(app_fire.world()) {
            if seen.insert(e) {
                bullet_vys.push(b.vel.y);
            }
        }
    }
    run_for(&mut app_fall, 1.0, PlayerInput::default());

    assert!(
        bullet_vys.len() >= 8,
        "expected sustained downward burst over 1 s at fireRate 0.0925 s, got {} bullets (CherryBroling.cs:153-165)",
        bullet_vys.len()
    );
    assert!(
        bullet_vys.iter().all(|&vy| vy < -300.0),
        "every mid-air Cherry bullet must have vy < -300, got {bullet_vys:?} (CherryBroling.cs:276-280, 320)"
    );
    let (fire_pos, _, _) = player_state(&mut app_fire);
    let (fall_pos, _, _) = player_state(&mut app_fall);
    assert!(
        fire_pos.y >= fall_pos.y + 20.0,
        "Cherry hovering with Fire held must end >= 20 px higher than without Fire: fire_y={} fall_y={} (CherryBroling.cs:281-293)",
        fire_pos.y,
        fall_pos.y
    );

    // On the floor with Down held, bullets fire horizontally at vx = 400 * dir
    // and Left/Right are ignored while firing (`CherryBroling.cs:146, 233-235`).
    let mut app_down = bro_app(22);
    run_for(&mut app_down, 0.05, PlayerInput::default());
    let mut down_vxs: Vec<f32> = Vec::new();
    let mut down_seen: HashSet<Entity> = HashSet::new();
    for i in 0..15 {
        step_app(
            &mut app_down,
            PlayerInput {
                move_y: -1.0,
                move_x: -1.0,
                fire_held: true,
                fire_just_pressed: i == 0,
                ..Default::default()
            },
        );
        let mut q = app_down
            .world_mut()
            .query_filtered::<(Entity, &Bullet), Without<StrikeBox>>();
        for (e, b) in q.iter(app_down.world()) {
            if down_seen.insert(e) {
                down_vxs.push(b.vel.x);
            }
        }
    }
    assert!(
        !down_vxs.is_empty(),
        "Cherry grounded with Down + Fire must fire bullets (CherryBroling.cs:233-235)"
    );
    assert!(
        down_vxs.iter().all(|&vx| (vx - 400.0).abs() < 1e-2),
        "Cherry grounded with Down held must fire bullets with vx == 400 (ignoring Left/Right), got {down_vxs:?} (CherryBroling.cs:146, 235)"
    );
}

#[test]
fn cherry_special_fires_rocket_and_somersaults() {
    let mut app = bro_app(22);
    let mut app_ref = bro_app(22);
    run_for(&mut app, 0.05, PlayerInput::default());
    run_for(&mut app_ref, 0.05, PlayerInput::default());

    let jump = PlayerInput {
        jump_just_pressed: true,
        jump_button_just_pressed: true,
        jump_held: true,
        ..Default::default()
    };
    run_for(&mut app, 0.22, jump);
    run_for(&mut app_ref, 0.22, jump);

    let ammo_before = player_ammo(&mut app);
    step_app(
        &mut app,
        PlayerInput {
            special_just_pressed: true,
            ..Default::default()
        },
    );
    step_app(&mut app_ref, PlayerInput::default());

    assert_eq!(
        player_ammo(&mut app),
        ammo_before - 1,
        "Cherry special must spend 1 ammo (CherryBroling.cs:377)"
    );

    let rockets: Vec<Bullet> = bullets(&mut app)
        .into_iter()
        .map(|(b, _)| b)
        .filter(|b| b.def.class == "Rocket")
        .collect();
    assert_eq!(
        rockets.len(),
        1,
        "Cherry special must fire exactly 1 Rocket bullet (CherryBroling.cs:400)"
    );
    assert!(
        (rockets[0].vel.y - (-444.0)).abs() <= 5.0,
        "Cherry Rocket must have vy == -444 (±5), got {} (CherryBroling.cs:400)",
        rockets[0].vel.y
    );

    let (p_after, _) = player_full(&mut app);
    let (p_ref, _) = player_full(&mut app_ref);
    let vy_growth = p_after.vel.y - p_ref.vel.y;
    assert!(
        (vy_growth - 185.0).abs() <= 1.0,
        "Cherry vy must grow by 185 (-0.5 * -370), got delta {} (CherryBroling.cs:397)",
        vy_growth
    );

    let body_rect = app
        .world_mut()
        .query_filtered::<&Sprite, (With<Player>, Without<GunVisual>)>()
        .single(app.world())
        .unwrap()
        .rect
        .expect("Cherry body sprite rect");
    let body_row = (body_rect.min.y / BODY_SIZE).round() as usize;
    assert_eq!(
        body_row, 7,
        "Cherry special somersault must render body row 7 (CherryBroling.cs:360)"
    );
}

#[test]
fn cherry_knife_kick_bounces_off_a_mook() {
    let mut app = bro_app(22);
    run_for(&mut app, 0.05, PlayerInput::default());
    let (start_pos, _, _) = player_state(&mut app);
    let mook = spawn_mook(&mut app, Vec2::new(start_pos.x + 16.0, 8.0), 8);
    // Prime StrikeHits.enemies with the heavy Mook.
    step_app(&mut app, PlayerInput::default());

    step_app(
        &mut app,
        PlayerInput {
            melee_just_pressed: true,
            ..Default::default()
        },
    );

    let mut max_vy = f32::NEG_INFINITY;
    for _ in 0..30 {
        step_app(&mut app, PlayerInput::default());
        let (p, _) = player_full(&mut app);
        if p.vel.y > max_vy {
            max_vy = p.vel.y;
        }
    }

    assert!(
        app.world().get_entity(mook).is_err()
            || app
                .world()
                .get::<crate::doodads::Mook>(mook)
                .is_none_or(|m| !m.alive),
        "heavy Mook (hp 8) at +16 px must die from one Cherry knife-kick (CherryBroling.cs:425)"
    );
    assert!(
        (max_vy - 400.0).abs() <= 1.0,
        "Cherry knife-kick hit must bounce hero with vy == 400, got max_vy={} (CherryBroling.cs:433)",
        max_vy
    );
}

#[test]
fn brocketeer_hover_lasts_two_point_two_seconds() {
    let mut app = bro_app(27);
    {
        let mut grid = app.world_mut().resource_mut::<TerrainGrid>();
        grid.height = 20;
        grid.cells = vec![vec![0; grid.width]; grid.height];
        grid.back = vec![vec![0; grid.width]; grid.height];
        for cell in &mut grid.cells[0][..] {
            *cell = 2;
        }
        // Two-tile starting ledge at row 14 (top Y = 232) over the row-0 floor (top Y = 8).
        grid.cells[14][2] = 2;
        grid.cells[14][3] = 2;
        let hp = TerrainHealth::from_grid(&grid);
        app.insert_resource(hp);
    }
    let pe = app
        .world_mut()
        .query_filtered::<Entity, With<Player>>()
        .single(app.world())
        .unwrap();
    {
        let mut tf = app.world_mut().get_mut::<Transform>(pe).unwrap();
        tf.translation.x = 48.0;
        tf.translation.y = 232.0 + SPRITE_OFFSET_Y;
        let mut p = app.world_mut().get_mut::<Player>(pe).unwrap();
        p.grounded = true;
        p.vel = Vec2::ZERO;
    }

    // Ground jump right off the ledge while holding Jump (`TheBrocketeer.cs:135-197, 286-305`,
    // `TheBrocketeer` prefab `hoverDuration = 2.2`).
    let jump_right = PlayerInput {
        jump_just_pressed: true,
        jump_button_just_pressed: true,
        jump_held: true,
        move_x: 1.0,
        ..Default::default()
    };
    let hover = PlayerInput {
        jump_held: true,
        ..Default::default()
    };

    let mut min_y_first_2s = f32::INFINITY;
    for i in 0..120 {
        let inp = if i == 0 {
            jump_right
        } else if i < 15 {
            PlayerInput {
                jump_held: true,
                move_x: 1.0,
                ..Default::default()
            }
        } else {
            hover
        };
        step_app(&mut app, inp);
        let (pos, _, _) = player_state(&mut app);
        min_y_first_2s = min_y_first_2s.min(pos.y);
    }
    assert!(
        min_y_first_2s > 8.5,
        "Brocketeer feet must stay above the floor (Y=8) for at least 2 s while hovering, min_y={min_y_first_2s} (TheBrocketeer.cs:146-197)"
    );

    // 2.1 s total (126 frames): hover_time must still be > 0.
    run_for(&mut app, 0.10, hover);
    let ht_21 = app
        .world()
        .resource::<ActiveSpecialBuffs>()
        .brocketeer
        .hover_time;
    assert!(
        ht_21 > 0.0,
        "Brocketeer hover_time must be > 0 at 2.1 s, got {ht_21} (TheBrocketeer prefab hoverDuration=2.2)"
    );

    // 2.3 s total (138 frames): hover_time must have reached 0.
    run_for(&mut app, 0.20, hover);
    let ht_23 = app
        .world()
        .resource::<ActiveSpecialBuffs>()
        .brocketeer
        .hover_time;
    assert_eq!(
        ht_23, 0.0,
        "Brocketeer hover_time must be 0 at 2.3 s, got {ht_23} (TheBrocketeer prefab hoverDuration=2.2)"
    );
}

#[test]
fn brocketeer_dive_blasts_on_impact() {
    use crate::player::bros::brocketeer::DivePhase;

    let mut app = bro_app(27);
    {
        let mut grid = app.world_mut().resource_mut::<TerrainGrid>();
        grid.width = 30;
        grid.height = 16;
        grid.cells = vec![vec![0; grid.width]; grid.height];
        grid.back = vec![vec![0; grid.width]; grid.height];
        for cell in &mut grid.cells[0][..] {
            *cell = 2;
        }
        // Starting ledge at row 5 (top Y = 88, 80 px above floor Y = 8).
        grid.cells[5][2] = 2;
        grid.cells[5][3] = 2;
        let hp = TerrainHealth::from_grid(&grid);
        app.insert_resource(hp);
    }
    let pe = app
        .world_mut()
        .query_filtered::<Entity, With<Player>>()
        .single(app.world())
        .unwrap();
    {
        let mut tf = app.world_mut().get_mut::<Transform>(pe).unwrap();
        tf.translation.x = 52.0;
        tf.translation.y = 88.0 + SPRITE_OFFSET_Y;
        let mut p = app.world_mut().get_mut::<Player>(pe).unwrap();
        p.grounded = true;
        p.vel = Vec2::ZERO;
    }

    // Walk right off the 80 px ledge into mid-air over the open floor.
    run_for(
        &mut app,
        0.18,
        PlayerInput {
            move_x: 1.0,
            ..Default::default()
        },
    );
    let (air_pos, _, _) = player_state(&mut app);
    assert!(
        !player_full(&mut app).0.grounded && air_pos.y >= 76.0,
        "Brocketeer should be airborne ~80 px above floor, got y={}",
        air_pos.y
    );

    let ammo_before = player_ammo(&mut app);
    step_app(
        &mut app,
        PlayerInput {
            special_just_pressed: true,
            ..Default::default()
        },
    );
    assert_eq!(
        player_ammo(&mut app),
        ammo_before - 1,
        "Brocketeer special must spend 1 ammo (TheBrocketeer.cs:319)"
    );

    let mut saw_dive = false;
    let mut tested_second_press = false;
    let mut mook: Option<Entity> = None;
    let mut impact_x = 0.0_f32;
    let mut landing_invuln = 0.0_f32;
    let mut landed_after_dive = false;

    for _ in 0..120 {
        let dive_phase = app.world().resource::<ActiveSpecialBuffs>().brocketeer.dive;
        let press_again = dive_phase == DivePhase::Dive && !tested_second_press;
        if press_again {
            tested_second_press = true;
        }
        step_app(
            &mut app,
            PlayerInput {
                special_just_pressed: press_again,
                ..Default::default()
            },
        );
        if press_again {
            assert_eq!(
                player_ammo(&mut app),
                ammo_before - 1,
                "second Special press during dive must cost 0 ammo (TheBrocketeer.cs:317)"
            );
        }

        let phase_now = app.world().resource::<ActiveSpecialBuffs>().brocketeer.dive;
        let (p, _) = player_full(&mut app);
        let (pos, _, _) = player_state(&mut app);
        if phase_now == DivePhase::Dive && !p.grounded {
            assert!(
                (p.vel.x - p.vel.y.abs()).abs() < 1e-3,
                "during right-facing dive vx must equal |vy|, got vel={:?} (TheBrocketeer.cs:422-429)",
                p.vel
            );
            if !saw_dive {
                saw_dive = true;
                // Dive is 45 degrees (vx == |vy|), so landing X is pos.x + (pos.y - 8.0).
                let predicted_impact_x = pos.x + (pos.y - 8.0);
                mook = Some(spawn_mook(
                    &mut app,
                    Vec2::new(predicted_impact_x + 60.0, 8.0),
                    4,
                ));
            }
        }
        if saw_dive && phase_now == DivePhase::None && p.grounded {
            landed_after_dive = true;
            impact_x = pos.x;
            landing_invuln = app.world().get::<PlayerLife>(pe).unwrap().invuln;
            break;
        }
    }

    assert!(saw_dive, "Brocketeer must enter DivePhase::Dive");
    assert!(
        tested_second_press,
        "test must exercise second Special press during dive"
    );
    assert!(landed_after_dive, "Brocketeer must land after dive");
    assert!(
        landing_invuln > 0.0,
        "Brocketeer must have life.invuln > 0 on dive landing, got {landing_invuln} (TheBrocketeer.cs:274)"
    );

    // Step one more frame so `resolve_doodad_hits` resolves the blast StrikeBox.
    step_app(&mut app, PlayerInput::default());
    let mook_e = mook.expect("mook spawned 60 px from impact");
    assert!(
        app.world().get_entity(mook_e).is_err()
            || app
                .world()
                .get::<crate::doodads::Mook>(mook_e)
                .is_none_or(|m| !m.alive),
        "Mook 60 px from impact (impact_x={impact_x:.1}) must die from 25-dmg blast within (80, 30) (TheBrocketeer.cs:544)"
    );
}

#[test]
fn brocketeer_jetpack_punch_throws_mooks_back() {
    let mut app = bro_app(27);
    app.insert_resource(crate::doodads::DoodadSprites::default());
    run_for(&mut app, 0.05, PlayerInput::default());
    let (start_pos, _, _) = player_state(&mut app);
    let mook = spawn_mook(&mut app, Vec2::new(start_pos.x + 14.0, 8.0), 8);
    // Prime StrikeHits.enemies with the heavy Mook.
    step_app(&mut app, PlayerInput::default());

    step_app(
        &mut app,
        PlayerInput {
            melee_just_pressed: true,
            ..Default::default()
        },
    );

    let mut corpse_vx: Option<f32> = None;
    let mut x_at_hit: Option<f32> = None;
    let mut min_x_after_hit = f32::INFINITY;
    let mut saw_backward_vel = false;

    for _ in 0..30 {
        step_app(&mut app, PlayerInput::default());
        if corpse_vx.is_none() {
            let mut q = app.world_mut().query::<&crate::doodads::MookCorpse>();
            if let Some(c) = q.iter(app.world()).next() {
                corpse_vx = Some(c.vel.x);
                x_at_hit = Some(player_state(&mut app).0.x);
            }
        } else {
            let (p, _) = player_full(&mut app);
            let (pos, _, _) = player_state(&mut app);
            if p.vel.x < -10.0 {
                saw_backward_vel = true;
            }
            min_x_after_hit = min_x_after_hit.min(pos.x);
        }
    }

    assert!(
        app.world().get_entity(mook).is_err()
            || app
                .world()
                .get::<crate::doodads::Mook>(mook)
                .is_none_or(|m| !m.alive),
        "heavy Mook (hp 8) at +14 px must die from one JetpackPunch (BroBase.cs:1060-1065)"
    );
    let cvx = corpse_vx.expect("fatal JetpackPunch must spawn a MookCorpse");
    assert!(
        (cvx - 600.0).abs() <= 1.0,
        "JetpackPunch corpse must start with vx == 600, got {cvx} (BroBase.cs:1061-1065)"
    );
    let hit_x = x_at_hit.unwrap();
    assert!(
        saw_backward_vel && min_x_after_hit < hit_x - 1.0,
        "Brocketeer must recoil backward after JetpackPunch hit: hit_x={hit_x:.2} min_x={min_x_after_hit:.2} saw_backward_vel={saw_backward_vel} (BroBase.cs:1079-1080)"
    );
}

#[test]
fn seth_brondle_telefrag_replaces_the_mook() {
    let mut app = bro_app(38);
    run_for(&mut app, 0.05, PlayerInput::default());
    let (start_pos, _, _) = player_state(&mut app);
    let mook_pos = Vec2::new(start_pos.x + 60.0, 8.0);
    let mook = spawn_mook(&mut app, mook_pos, 4);
    // Prime StrikeHits.enemies with the living Mook.
    step_app(&mut app, PlayerInput::default());

    let ammo_before = player_ammo(&mut app);
    assert_eq!(ammo_before, 6, "BrondleFly.prefab originalSpecialAmmo = 6");

    step_app(
        &mut app,
        PlayerInput {
            special_just_pressed: true,
            ..Default::default()
        },
    );
    run_for(&mut app, 0.25, PlayerInput::default());

    assert!(
        app.world().get_entity(mook).is_err()
            || app
                .world()
                .get::<crate::doodads::Mook>(mook)
                .is_none_or(|m| !m.alive),
        "Mook at +60 px must die to Seth Brondle's TeleFrag (BrondleFly.cs:269-322)"
    );
    let (pos, _, _) = player_state(&mut app);
    assert!(
        (pos - mook_pos).length() <= 2.0,
        "Seth Brondle must stand at the telefragged Mook's position {mook_pos:?}, got {pos:?} (BrondleFly.cs:312, 330)"
    );
    assert_eq!(
        player_ammo(&mut app),
        ammo_before - 1,
        "TeleFrag moving 60 px (> 16 px) must spend 1 ammo (BrondleFly.cs:325-328)"
    );
    let (player, _) = player_full(&mut app);
    let buffs = app.world().resource::<ActiveSpecialBuffs>();
    let look = super::super::bros::body_look(38, buffs, &player)
        .expect("bloody Seth Brondle must override body_look");
    assert_eq!(
        look.sheet,
        Some(super::super::bros::seth_brondle::EXTRA_BLOODY),
        "Seth Brondle must switch to EXTRA_BLOODY after a telefrag kill (BrondleFly.cs:319-321)"
    );
}

#[test]
fn seth_brondle_short_teleport_costs_no_ammo() {
    // 1) Blocked ahead: solid wall at cols 5..=12 leaves only col 4 (16 px away) open.
    let mut blocked_app = bro_app(38);
    {
        let mut grid = blocked_app.world_mut().resource_mut::<TerrainGrid>();
        grid.width = 30;
        grid.height = 16;
        grid.cells = vec![vec![0; grid.width]; grid.height];
        grid.back = vec![vec![0; grid.width]; grid.height];
        for cell in &mut grid.cells[0][..] {
            *cell = 2;
        }
        for row in &mut grid.cells[1..12] {
            for cell in &mut row[5..=12] {
                *cell = 2;
            }
        }
        let hp = TerrainHealth::from_grid(&grid);
        blocked_app.insert_resource(hp);
    }
    run_for(&mut blocked_app, 0.05, PlayerInput::default());
    assert_eq!(player_ammo(&mut blocked_app), 6);
    step_app(
        &mut blocked_app,
        PlayerInput {
            special_just_pressed: true,
            ..Default::default()
        },
    );
    run_for(&mut blocked_app, 0.25, PlayerInput::default());
    assert_eq!(
        player_ammo(&mut blocked_app),
        6,
        "teleporting <= 16 px must not spend ammo (BrondleFly.cs:325-328)"
    );
    let (blocked_pos, _, _) = player_state(&mut blocked_app);
    let blocked_grid = blocked_app.world().resource::<TerrainGrid>();
    assert!(
        !crate::terrain::collides_solid_centered(
            blocked_grid,
            blocked_pos + Vec2::new(0.0, TERRAIN_HALF.y),
            TERRAIN_HALF,
        ),
        "Seth Brondle must remain outside solid cells after short teleport, pos={blocked_pos:?}"
    );

    // 2) Open floor: moves 80 px forward and spends 1 ammo.
    let mut open_app = bro_app(38);
    run_for(&mut open_app, 0.05, PlayerInput::default());
    let (start_pos, _, _) = player_state(&mut open_app);
    assert_eq!(player_ammo(&mut open_app), 6);
    step_app(
        &mut open_app,
        PlayerInput {
            special_just_pressed: true,
            ..Default::default()
        },
    );
    run_for(&mut open_app, 0.25, PlayerInput::default());
    let (open_pos, _, _) = player_state(&mut open_app);
    assert!(
        (open_pos.x - (start_pos.x + 80.0)).abs() <= 2.0,
        "in open space Seth Brondle must teleport 80 px forward ({} -> {}, expected {}) (BrondleFly.cs:269-270)",
        start_pos.x,
        open_pos.x,
        start_pos.x + 80.0
    );
    assert_eq!(
        player_ammo(&mut open_app),
        5,
        "80 px teleport in open space must spend 1 ammo (BrondleFly.cs:325-328)"
    );
}

#[test]
fn seth_brondle_hovers_for_four_seconds() {
    let mut app = bro_app(38);
    run_for(&mut app, 0.05, PlayerInput::default());

    // First Jump from ground.
    run_for(
        &mut app,
        0.15,
        PlayerInput {
            jump_just_pressed: true,
            jump_button_just_pressed: true,
            jump_held: true,
            ..Default::default()
        },
    );
    // Second Jump press in the air starts 4 s hover.
    step_app(
        &mut app,
        PlayerInput {
            jump_just_pressed: true,
            jump_button_just_pressed: true,
            ..Default::default()
        },
    );
    assert!(
        app.world()
            .resource::<ActiveSpecialBuffs>()
            .seth_brondle
            .hovering,
        "second Jump press in the air must start hover (BrondleFly.cs:456-472)"
    );
    let (hover_start, _, _) = player_state(&mut app);

    // Hold within 40 px of the start height for 3.5 s.
    run_for(&mut app, 3.5, PlayerInput::default());
    let (pos_35, _, _) = player_state(&mut app);
    assert!(
        (pos_35.y - hover_start.y).abs() <= 40.0,
        "hover must hold height within 40 px for 3.5 s (start={}, at 3.5 s={}) (BrondleFly.cs:505-515)",
        hover_start.y,
        pos_35.y
    );
    assert!(
        app.world()
            .resource::<ActiveSpecialBuffs>()
            .seth_brondle
            .hovering,
        "hovering must still be true at 3.5 s (BrondleFly.cs:58, 175)"
    );

    // At 4.1 s total, hover must have expired.
    run_for(&mut app, 0.6, PlayerInput::default());
    assert!(
        !app.world()
            .resource::<ActiveSpecialBuffs>()
            .seth_brondle
            .hovering,
        "hovering must be false at 4.1 s (BrondleFly.cs:175-180)"
    );

    // A third Jump press cancels hover immediately with +90 vy boost.
    let mut cancel_app = bro_app(38);
    run_for(&mut cancel_app, 0.05, PlayerInput::default());
    run_for(
        &mut cancel_app,
        0.15,
        PlayerInput {
            jump_just_pressed: true,
            jump_button_just_pressed: true,
            jump_held: true,
            ..Default::default()
        },
    );
    step_app(
        &mut cancel_app,
        PlayerInput {
            jump_just_pressed: true,
            jump_button_just_pressed: true,
            ..Default::default()
        },
    );
    assert!(
        cancel_app
            .world()
            .resource::<ActiveSpecialBuffs>()
            .seth_brondle
            .hovering
    );
    run_for(&mut cancel_app, 0.2, PlayerInput::default());
    assert!(
        cancel_app
            .world()
            .resource::<ActiveSpecialBuffs>()
            .seth_brondle
            .hovering
    );
    step_app(
        &mut cancel_app,
        PlayerInput {
            jump_just_pressed: true,
            jump_button_just_pressed: true,
            ..Default::default()
        },
    );
    assert!(
        !cancel_app
            .world()
            .resource::<ActiveSpecialBuffs>()
            .seth_brondle
            .hovering,
        "third Jump press must cancel hover at once (BrondleFly.cs:474-484)"
    );
}

#[test]
fn bro_caesar_minigun_winds_up_first() {
    use std::collections::HashSet;

    let mut app = bro_app(44);
    run_for(&mut app, 0.05, PlayerInput::default());

    let mut seen: HashSet<Entity> = HashSet::new();
    let mut bullet_stats: Vec<(i32, f32)> = Vec::new();

    // First 20 frames (0.333 s < 0.35 s prefab miniGunFireDelay): zero bullets.
    for i in 0..20 {
        step_app(
            &mut app,
            PlayerInput {
                fire_held: true,
                fire_just_pressed: i == 0,
                ..Default::default()
            },
        );
        let mut bq = app.world_mut().query::<(Entity, &Bullet)>();
        for (e, b) in bq.iter(app.world()) {
            if seen.insert(e) {
                bullet_stats.push((b.def.damage, b.vel.x));
            }
        }
    }
    assert!(
        seen.is_empty(),
        "BroCaesar minigun must not fire before 0.33 s wind-up (BroCeasar.prefab miniGunFireDelay=0.35), got {}",
        seen.len()
    );

    // Remaining 40 frames (up to 1.0 s total holding fire): >= 17 bullets, damage 2, vx 400.
    for _ in 0..40 {
        step_app(
            &mut app,
            PlayerInput {
                fire_held: true,
                ..Default::default()
            },
        );
        let mut bq = app.world_mut().query::<(Entity, &Bullet)>();
        for (e, b) in bq.iter(app.world()) {
            if seen.insert(e) {
                bullet_stats.push((b.def.damage, b.vel.x));
            }
        }
    }
    assert!(
        bullet_stats.len() >= 17,
        "BroCaesar minigun must fire at least 17 bullets by 1.0 s (BroCeasar.cs:275-285), got {}",
        bullet_stats.len()
    );
    for (dmg, vx) in &bullet_stats {
        assert_eq!(
            *dmg, 2,
            "BroCaesar bullet damage must be 2 (BroCeasar.prefab)"
        );
        assert!(
            (*vx - 400.0).abs() < 0.1,
            "BroCaesar bullet vx must be 400 (BroCeasar.cs:319), got {vx}"
        );
    }

    // In the air, firing slows BroCaesar's fall (`yI += clamp(3*m, 3, 16)`, BroCeasar.cs:360-364).
    let mut air_idle = bro_app(44);
    run_for(&mut air_idle, 0.05, PlayerInput::default());
    step_app(
        &mut air_idle,
        PlayerInput {
            jump_just_pressed: true,
            jump_button_just_pressed: true,
            jump_held: true,
            ..Default::default()
        },
    );
    run_for(&mut air_idle, 0.45, PlayerInput::default());
    let (idle_pos, _, _) = player_state(&mut air_idle);

    let mut air_fire = bro_app(44);
    run_for(&mut air_fire, 0.05, PlayerInput::default());
    // Spin up on the ground first so bullets fire immediately on jump.
    for i in 0..24 {
        step_app(
            &mut air_fire,
            PlayerInput {
                fire_held: true,
                fire_just_pressed: i == 0,
                ..Default::default()
            },
        );
    }
    step_app(
        &mut air_fire,
        PlayerInput {
            jump_just_pressed: true,
            jump_button_just_pressed: true,
            jump_held: true,
            fire_held: true,
            ..Default::default()
        },
    );
    run_for(
        &mut air_fire,
        0.45,
        PlayerInput {
            fire_held: true,
            ..Default::default()
        },
    );
    let (fire_pos, _, _) = player_state(&mut air_fire);
    assert!(
        fire_pos.y > idle_pos.y + 10.0,
        "BroCaesar must fall more slowly while firing in the air (idle y={}, firing y={}) (BroCeasar.cs:360-364)",
        idle_pos.y,
        fire_pos.y
    );
}

#[test]
fn bro_caesar_special_slams_without_rocket() {
    use crate::player::bros::ground_wave::{ExplosionGroundWave, WaveKind};
    use std::collections::HashSet;

    let mut app = bro_app(44);
    run_for(&mut app, 0.05, PlayerInput::default());

    let ammo_before = app
        .world_mut()
        .query::<&Player>()
        .single(app.world())
        .unwrap()
        .special_ammo;

    step_app(
        &mut app,
        PlayerInput {
            special_just_pressed: true,
            ..Default::default()
        },
    );
    let ammo_after_launch = app
        .world_mut()
        .query::<&Player>()
        .single(app.world())
        .unwrap()
        .special_ammo;
    assert_eq!(
        ammo_after_launch, ammo_before,
        "BroCaesar slam must spend ammo on landing, not launch (BroCeasar.cs:376)"
    );

    let mut seen_bullets: HashSet<Entity> = HashSet::new();
    let mut leap_vels: Vec<Vec2> = Vec::new();
    let mut saw_explosive_bullet = false;
    let mut giant_waves: HashSet<Entity> = HashSet::new();
    let mut saw_left_true = false;
    let mut saw_right_true = false;
    let mut saw_air_waves = false;

    for _ in 0..90 {
        step_app(&mut app, PlayerInput::default());
        {
            let mut bq = app.world_mut().query::<(Entity, &Bullet)>();
            for (e, b) in bq.iter(app.world()) {
                if b.def.explode_range > 0.0 {
                    saw_explosive_bullet = true;
                }
                if seen_bullets.insert(e) && b.def.class != "StrikeBox" {
                    leap_vels.push(b.vel);
                }
            }
        }
        {
            let mut wq = app.world_mut().query::<(Entity, &ExplosionGroundWave)>();
            for (e, w) in wq.iter(app.world()) {
                if w.kind == WaveKind::Giant {
                    giant_waves.insert(e);
                    if w.left_wave {
                        saw_left_true = true;
                    }
                    if w.right_wave {
                        saw_right_true = true;
                    }
                    if w.create_air_waves {
                        saw_air_waves = true;
                    }
                }
            }
        }
    }

    assert!(
        !saw_explosive_bullet,
        "BroCaesar special must never spawn an explosive rocket (specialProjectile is unused, BroCeasar.cs:29)"
    );
    assert!(
        !leap_vels.is_empty(),
        "BroCaesar special leap must fire backward-down minigun bullets (BroCeasar.cs:165-174, 340-346)"
    );
    for vel in &leap_vels {
        assert!(
            vel.x < 0.0 && vel.y < 0.0,
            "BroCaesar leap bullets must fire backward and down (vx < 0, vy < 0), got {vel:?}"
        );
    }
    assert_eq!(
        giant_waves.len(),
        1,
        "BroCaesar landing must spawn exactly one Giant wave (BroCeasar.cs:370), got {}",
        giant_waves.len()
    );
    assert!(
        !saw_left_true && saw_right_true,
        "BroCaesar Giant wave must travel forward only (BroCeasar.cs:379-386)"
    );
    assert!(
        !saw_air_waves,
        "BroCaesar Giant wave must have create_air_waves == false (BroCeasar.cs:370)"
    );
    let ammo_after = app
        .world_mut()
        .query::<&Player>()
        .single(app.world())
        .unwrap()
        .special_ammo;
    assert_eq!(
        ammo_after,
        ammo_before - 1,
        "BroCaesar slam must deduct 1 ammo on landing (BroCeasar.cs:376)"
    );
}

#[test]
fn double_bro_seven_ammo_selects_the_gadget() {
    use crate::player::bros::double_bro_seven::{Gadget, MartiniShard, gadget_for_ammo};

    assert_eq!(gadget_for_ammo(5), Gadget::TearGas);
    assert_eq!(gadget_for_ammo(4), Gadget::Martini);
    assert_eq!(gadget_for_ammo(3), Gadget::Jetpack);
    assert_eq!(gadget_for_ammo(2), Gadget::Laser);
    assert_eq!(gadget_for_ammo(1), Gadget::Balaclava);
    assert_eq!(gadget_for_ammo(0), Gadget::None);

    let mut app = bro_app(25);
    run_for(&mut app, 0.05, PlayerInput::default());
    let start_ammo = app
        .world_mut()
        .query::<&Player>()
        .single(app.world())
        .unwrap()
        .special_ammo;
    assert_eq!(
        start_ammo, 4,
        "DoubleBroSeven prefab originalSpecialAmmo is 4"
    );

    let press_special = PlayerInput {
        special_just_pressed: true,
        ..Default::default()
    };

    // Press 1 (ammo 4): Martini -> spawns MartiniShard glass, increments martinis, ammo -> 3.
    step_app(&mut app, press_special);
    assert_eq!(
        app.world()
            .resource::<ActiveSpecialBuffs>()
            .double_bro_seven
            .gadget,
        Gadget::Martini,
        "4 ammo selects Martini (DoubleBroSevenSpecialType.cs:8)"
    );
    let mut saw_martini_glass = false;
    for _ in 0..60 {
        step_app(&mut app, PlayerInput::default());
        if app
            .world_mut()
            .query::<&MartiniShard>()
            .iter(app.world())
            .count()
            > 0
        {
            saw_martini_glass = true;
        }
    }
    assert!(
        saw_martini_glass,
        "Martini FL10 must throw empty glass with MartiniShard (DoubleBroSeven.cs:452-458, 507)"
    );
    assert_eq!(
        app.world()
            .resource::<ActiveSpecialBuffs>()
            .double_bro_seven
            .martinis,
        1,
        "Martini FL5 must increment martinis counter (DoubleBroSeven.cs:503)"
    );
    assert_eq!(
        app.world_mut()
            .query::<&Player>()
            .single(app.world())
            .unwrap()
            .special_ammo,
        3
    );

    // Press 2 (ammo 3): Jetpack -> launches upward & spawns FlameWallExplosion, ammo -> 2.
    step_app(&mut app, press_special);
    assert_eq!(
        app.world()
            .resource::<ActiveSpecialBuffs>()
            .double_bro_seven
            .gadget,
        Gadget::Jetpack,
        "3 ammo selects Jetpack (DoubleBroSevenSpecialType.cs:6)"
    );
    let mut peak_y = 0.0_f32;
    let mut saw_flame_wall = false;
    for _ in 0..160 {
        step_app(&mut app, PlayerInput::default());
        let y = app
            .world_mut()
            .query_filtered::<&Transform, With<Player>>()
            .single(app.world())
            .unwrap()
            .translation
            .y
            - SPRITE_OFFSET_Y;
        peak_y = peak_y.max(y);
        if app
            .world_mut()
            .query::<&FlameWallExplosion>()
            .iter(app.world())
            .count()
            > 0
        {
            saw_flame_wall = true;
        }
    }
    assert!(
        saw_flame_wall,
        "Jetpack FL5 must spawn LIFTOFF_WALL_SMALL flame wall (DoubleBroSeven.cs:439-442)"
    );
    assert!(
        peak_y > 60.0,
        "Jetpack must lift Bond high above the floor (peak_y={peak_y})"
    );
    assert_eq!(
        app.world_mut()
            .query::<&Player>()
            .single(app.world())
            .unwrap()
            .special_ammo,
        2
    );

    // Press 3 (ammo 2): Laser -> sweeps 265..=120 degrees, ammo -> 1.
    step_app(&mut app, press_special);
    assert_eq!(
        app.world()
            .resource::<ActiveSpecialBuffs>()
            .double_bro_seven
            .gadget,
        Gadget::Laser,
        "2 ammo selects Laser (DoubleBroSevenSpecialType.cs:5)"
    );
    let mut saw_angle_drop = false;
    for _ in 0..120 {
        step_app(&mut app, PlayerInput::default());
        let st = &app
            .world()
            .resource::<ActiveSpecialBuffs>()
            .double_bro_seven;
        if st.gadget == Gadget::Laser && st.laser_angle < 200.0 {
            saw_angle_drop = true;
        }
    }
    assert!(
        saw_angle_drop,
        "Laser watch must sweep from 265 down to 120 degrees (DoubleBroSeven.cs:159-167)"
    );
    assert_eq!(
        app.world_mut()
            .query::<&Player>()
            .single(app.world())
            .unwrap()
            .special_ammo,
        1
    );

    // Press 4 (ammo 1): Balaclava -> puts on mask, hides player, ammo -> 0.
    step_app(&mut app, press_special);
    assert_eq!(
        app.world()
            .resource::<ActiveSpecialBuffs>()
            .double_bro_seven
            .gadget,
        Gadget::Balaclava,
        "1 ammo selects Balaclava (DoubleBroSevenSpecialType.cs:4)"
    );
    run_for(&mut app, 0.3, PlayerInput::default());
    assert!(
        app.world().resource::<ActiveSpecialBuffs>().hides_player(),
        "Balaclava must enable hides_player() (DoubleBroSeven.cs:177-180)"
    );
    assert_eq!(
        app.world_mut()
            .query::<&Player>()
            .single(app.world())
            .unwrap()
            .special_ammo,
        0,
        "ammo must end at 0 after all four gadgets"
    );
}

#[test]
fn double_bro_seven_laser_sweeps_through_a_wall() {
    let mut app = bro_app(25);
    // Build a vertical brick wall in front of Bond (col 6, rows 1..=5, each HP 10)
    // and spawn a Mook behind it at +80 px (x = 48 + 80 = 128).
    {
        let mut grid = app.world_mut().resource_mut::<TerrainGrid>();
        for row in &mut grid.cells[1..=5] {
            row[6] = 2; // Brick (initial HP = 10)
        }
    }
    let initial_hp = TerrainHealth::from_grid(app.world().resource::<TerrainGrid>());
    app.insert_resource(initial_hp.clone());

    let hero_feet = app
        .world_mut()
        .query_filtered::<&Transform, With<Player>>()
        .single(app.world())
        .unwrap()
        .translation
        .truncate()
        - Vec2::new(0.0, SPRITE_OFFSET_Y);
    let mook_entity = spawn_mook(&mut app, Vec2::new(hero_feet.x + 80.0, hero_feet.y), 5);

    let press_special = PlayerInput {
        special_just_pressed: true,
        ..Default::default()
    };

    // Bring ammo from 4 -> 3 (Martini) -> 2 (Jetpack) through real special presses.
    step_app(&mut app, press_special);
    run_for(&mut app, 1.0, PlayerInput::default());
    step_app(&mut app, press_special);
    run_for(&mut app, 2.8, PlayerInput::default());

    assert_eq!(
        app.world_mut()
            .query::<&Player>()
            .single(app.world())
            .unwrap()
            .special_ammo,
        2,
        "must reach 2 ammo via real Martini + Jetpack presses before firing Laser"
    );

    // Trigger Laser Watch (ammo 2 -> 1) and let the sweep finish.
    step_app(&mut app, press_special);
    run_for(&mut app, 2.0, PlayerInput::default());

    let hp_after = app.world().resource::<TerrainHealth>();
    let damaged_wall_cells = (1..=5)
        .filter(|&row| hp_after.hp[row][6] < initial_hp.hp[row][6])
        .count();
    assert!(
        damaged_wall_cells >= 3,
        "Laser watch must damage at least 3 wall cells in front (got {damaged_wall_cells})"
    );

    let mook_dead = app
        .world()
        .get::<crate::doodads::Mook>(mook_entity)
        .is_none_or(|m| !m.alive);
    assert!(
        mook_dead,
        "Laser watch sweep must kill Mook at +80 px through the wall (DoubleBroSeven.cs:189-254)"
    );
}

#[test]
fn double_bro_seven_balaclava_hides_him_for_five_seconds() {
    use crate::player::bros::double_bro_seven::{EXTRA_BALACLAVA, MartiniShard, body_look};

    let mut app = bro_app(25);
    run_for(&mut app, 0.05, PlayerInput::default());

    let hero_feet = app
        .world_mut()
        .query_filtered::<&Transform, With<Player>>()
        .single(app.world())
        .unwrap()
        .translation
        .truncate()
        - Vec2::new(0.0, SPRITE_OFFSET_Y);

    // Spawn a Mook right where the thrown Martini glass lands (~40 px in front).
    let bystander = spawn_mook(&mut app, Vec2::new(hero_feet.x + 40.0, hero_feet.y), 5);

    let press_special = PlayerInput {
        special_just_pressed: true,
        ..Default::default()
    };

    // 1. Martini (ammo 4 -> 3): glass breaks without hurting anyone.
    step_app(&mut app, press_special);
    run_for(&mut app, 1.4, PlayerInput::default());
    assert_eq!(
        app.world_mut()
            .query::<&MartiniShard>()
            .iter(app.world())
            .count(),
        0,
        "Martini glass must have shattered on impact"
    );
    let (alive, hp) = {
        let m = app.world().get::<crate::doodads::Mook>(bystander).unwrap();
        let ex = app
            .world()
            .get::<crate::doodads::MookExtra>(bystander)
            .unwrap();
        (m.alive, ex.hp)
    };
    assert!(
        alive && hp == 5,
        "Martini glass must break without damaging Mooks (MartiniGlass.cs:16-26), got alive={alive} hp={hp}"
    );

    // 2. Spend Jetpack (ammo 3 -> 2) and Laser (ammo 2 -> 1) via real presses.
    step_app(&mut app, press_special);
    run_for(&mut app, 2.8, PlayerInput::default());
    step_app(&mut app, press_special);
    run_for(&mut app, 2.0, PlayerInput::default());
    assert_eq!(
        app.world_mut()
            .query::<&Player>()
            .single(app.world())
            .unwrap()
            .special_ammo,
        1
    );

    // 3. Balaclava (ammo 1 -> 0): hides Bond for 5 s and uses EXTRA_BALACLAVA.
    step_app(&mut app, press_special);
    run_for(&mut app, 0.3, PlayerInput::default());

    let look = {
        let player = app
            .world_mut()
            .query::<&Player>()
            .single(app.world())
            .unwrap()
            .clone();
        let buffs = app.world().resource::<ActiveSpecialBuffs>();
        body_look(buffs, &player)
    };
    assert_eq!(
        look.and_then(|l| l.sheet),
        Some(EXTRA_BALACLAVA),
        "body_look must use EXTRA_BALACLAVA while wearing balaclava (DoubleBroSeven.cs:412-417)"
    );

    // At 4.5 s total (0.3 + 4.2): still hidden!
    run_for(&mut app, 4.2, PlayerInput::default());
    assert!(
        app.world().resource::<ActiveSpecialBuffs>().hides_player(),
        "hides_player() must still be true at 4.5 s (DoubleBroSeven.cs:123-134, 364)"
    );

    // At 5.8 s total (4.5 + 1.3): balaclava expired and removed!
    run_for(&mut app, 1.3, PlayerInput::default());
    assert!(
        !app.world().resource::<ActiveSpecialBuffs>().hides_player(),
        "hides_player() must be false at 5.8 s after balaclava removal (DoubleBroSeven.cs:123-134)"
    );
}

#[test]
fn burt_fires_a_piercing_round_with_recoil() {
    let mut app = bro_app(37);
    run_for(&mut app, 0.05, PlayerInput::default());

    let pe = app
        .world_mut()
        .query_filtered::<Entity, With<Player>>()
        .single(app.world())
        .unwrap();

    // First shot while holding fire, facing right.
    step_app(
        &mut app,
        PlayerInput {
            fire_held: true,
            fire_just_pressed: true,
            ..Default::default()
        },
    );

    let first_shots: Vec<(Entity, Bullet)> = app
        .world_mut()
        .query::<(Entity, &Bullet)>()
        .iter(app.world())
        .map(|(e, b)| (e, b.clone()))
        .collect();
    assert_eq!(
        first_shots.len(),
        1,
        "Burt should fire one Elephant Gun round"
    );
    let (first_id, ref first_b) = first_shots[0];
    assert!(
        (first_b.vel.x - 1200.0).abs() < 1.0,
        "Elephant Gun vx must be 1200 px/s, got {}",
        first_b.vel.x
    );
    assert!(
        first_b.vel.y.abs() <= 10.0,
        "Elephant Gun vy must be within ±10, got {}",
        first_b.vel.y
    );
    assert_eq!(first_b.def.damage, 6, "Elephant Gun prefab damage is 6");
    assert_eq!(
        first_b.pierce_left, 3,
        "Elephant Gun prefab maxPenetrations is 3"
    );
    assert!(
        app.world().get::<Player>(pe).unwrap().vel.x < 0.0,
        "Elephant Gun must recoil Burt backward (vx < 0) when facing right"
    );

    // Hold fire continuously and record the exact time the second distinct bullet appears.
    let mut second_shot_time: Option<f32> = None;
    for step in 1..=30 {
        step_app(
            &mut app,
            PlayerInput {
                fire_held: true,
                ..Default::default()
            },
        );
        let new_shot = app
            .world_mut()
            .query::<(Entity, &Bullet)>()
            .iter(app.world())
            .any(|(e, _)| e != first_id);
        if new_shot {
            second_shot_time = Some(step as f32 / 60.0);
            break;
        }
    }
    let t2 = second_shot_time.expect("second Elephant Gun shot must fire while holding fire");
    assert!(
        t2 >= 0.3 - 1e-3,
        "next shot must fire no earlier than 0.3 s (extraFireDelay), got {t2:.4} s"
    );

    // Verify 1 wall penetration: bullet damages & passes through 1 brick wall to kill a Mook behind it.
    let mut app_wall = bro_app(37);
    {
        let mut grid = app_wall.world_mut().resource_mut::<TerrainGrid>();
        grid.cells[1][5] = 2; // Brick wall (HP 10) at col 5 (x = 80), 1 tile thick.
    }
    let hp = TerrainHealth::from_grid(app_wall.world().resource::<TerrainGrid>());
    app_wall.insert_resource(hp);
    run_for(&mut app_wall, 0.05, PlayerInput::default());
    let behind_wall = spawn_mook(&mut app_wall, Vec2::new(108.0, 8.0), 5);
    step_app(
        &mut app_wall,
        PlayerInput {
            fire_held: true,
            fire_just_pressed: true,
            ..Default::default()
        },
    );
    run_for(&mut app_wall, 0.15, PlayerInput::default());
    assert!(
        app_wall.world().resource::<TerrainHealth>().hp[1][5] < 10,
        "Elephant Gun round must damage the penetrated wall"
    );
    assert!(
        app_wall
            .world()
            .get::<crate::doodads::Mook>(behind_wall)
            .is_none_or(|m| !m.alive),
        "Elephant Gun round must penetrate 1 wall and kill a Mook behind it (BulletSnakeBroskin maxWallPenetrations = 1)"
    );
}

#[test]
fn burt_reticle_marks_and_the_guided_shot_kills() {
    use crate::player::bros::burt_brommer::{BurtMark, BurtReticle, GuidedShot};

    let mut app = bro_app(37);
    run_for(&mut app, 0.05, PlayerInput::default());

    let start_pos = app
        .world_mut()
        .query_filtered::<&Transform, With<Player>>()
        .single(app.world())
        .unwrap()
        .translation
        .truncate()
        - Vec2::new(0.0, SPRITE_OFFSET_Y);
    let ammo0 = app
        .world_mut()
        .query::<&Player>()
        .single(app.world())
        .unwrap()
        .special_ammo;

    let mook = spawn_mook(&mut app, Vec2::new(start_pos.x + 60.0, start_pos.y), 5);
    // Prime StrikeHits.enemies with the living Mook.
    step_app(&mut app, PlayerInput::default());

    // Start targeting system with Special.
    step_app(
        &mut app,
        PlayerInput {
            special_just_pressed: true,
            ..Default::default()
        },
    );
    let ammo_after = app
        .world_mut()
        .query::<&Player>()
        .single(app.world())
        .unwrap()
        .special_ammo;
    assert_eq!(ammo_after, ammo0 - 1, "Special must consume 1 ammo");
    assert_eq!(
        app.world_mut()
            .query::<&BurtReticle>()
            .iter(app.world())
            .count(),
        1,
        "BurtReticle must spawn while aiming"
    );
    {
        let player = app
            .world_mut()
            .query::<&Player>()
            .single(app.world())
            .unwrap()
            .clone();
        let buffs = app.world().resource::<ActiveSpecialBuffs>();
        assert_eq!(
            crate::player::bros::burt_brommer::body_look(buffs).map(|l| l.cell),
            Some((0, 9)),
            "body_look must be cell (0, 9) while aiming"
        );
        let gun = crate::player::bros::burt_brommer::gun_look(buffs, &player);
        assert!(
            !gun.hidden && gun.cell == (12, 0),
            "gun_look must hold frame 12 while aiming"
        );
    }

    // Sweep for 0.6 s with no directional key: reticle moves +75 px across the Mook at +60 px.
    run_for(&mut app, 0.6, PlayerInput::default());

    let pos_after_aim = app
        .world_mut()
        .query_filtered::<&Transform, With<Player>>()
        .single(app.world())
        .unwrap()
        .translation
        .truncate()
        - Vec2::new(0.0, SPRITE_OFFSET_Y);
    assert!(
        (pos_after_aim - start_pos).length() < 0.5,
        "hero must stand still while aiming (moved from {start_pos:?} to {pos_after_aim:?})"
    );
    assert!(
        app.world()
            .resource::<ActiveSpecialBuffs>()
            .burt_brommer
            .marks
            .contains(&mook),
        "Mook at +60 px must be marked after 0.6 s sweep"
    );
    assert!(
        app.world_mut()
            .query::<&BurtMark>()
            .iter(app.world())
            .any(|m| m.target == mook),
        "BurtMark visual must exist for the marked Mook"
    );

    // Press Fire to launch the guided shot and let it fly up to 1.0 s.
    step_app(
        &mut app,
        PlayerInput {
            fire_held: true,
            fire_just_pressed: true,
            ..Default::default()
        },
    );
    assert_eq!(
        app.world_mut()
            .query::<&BurtReticle>()
            .iter(app.world())
            .count(),
        0,
        "BurtReticle must despawn when aiming ends"
    );
    assert_eq!(
        app.world_mut()
            .query::<&BurtMark>()
            .iter(app.world())
            .count(),
        0,
        "BurtMark must despawn when aiming ends"
    );

    run_for(&mut app, 1.0, PlayerInput::default());
    let mook_dead = app
        .world()
        .get::<crate::doodads::Mook>(mook)
        .is_none_or(|m| !m.alive);
    assert!(
        mook_dead,
        "guided sniper shot must kill the marked Mook within 1 s"
    );

    // Without any key press, the guided shot must auto-fire at 5.0 s (tolerance 0.1 s).
    let mut app_auto = bro_app(37);
    run_for(&mut app_auto, 0.05, PlayerInput::default());
    step_app(
        &mut app_auto,
        PlayerInput {
            special_just_pressed: true,
            ..Default::default()
        },
    );
    let mut auto_fire_time: Option<f32> = None;
    for step in 1..=360 {
        step_app(&mut app_auto, PlayerInput::default());
        let has_shot = !app_auto
            .world_mut()
            .query::<&GuidedShot>()
            .iter(app_auto.world())
            .collect::<Vec<_>>()
            .is_empty();
        if has_shot {
            auto_fire_time = Some(step as f32 / 60.0);
            break;
        }
    }
    let t_auto = auto_fire_time.expect("guided shot must auto-fire after 5 s");
    assert!(
        (t_auto - 5.0).abs() <= 0.1,
        "auto-fire must happen at 5.0 ± 0.1 s, got {t_auto:.4} s"
    );
}

#[test]
fn burt_plants_a_satchel_on_a_mook_else_punches() {
    // 1) Living Mook at +8 px: Burt plants a sticky satchel on the Mook; it dies after 1 s.
    let mut app = bro_app(37);
    run_for(&mut app, 0.05, PlayerInput::default());
    let start_pos = app
        .world_mut()
        .query_filtered::<&Transform, With<Player>>()
        .single(app.world())
        .unwrap()
        .translation
        .truncate()
        - Vec2::new(0.0, SPRITE_OFFSET_Y);
    let mook = spawn_mook(&mut app, Vec2::new(start_pos.x + 8.0, start_pos.y), 5);
    // Prime StrikeHits.enemies with the living Mook.
    step_app(&mut app, PlayerInput::default());

    step_app(
        &mut app,
        PlayerInput {
            melee_just_pressed: true,
            ..Default::default()
        },
    );
    let stuck_on_mook = app
        .world_mut()
        .query::<&SachelPackSticky>()
        .iter(app.world())
        .any(|s| s.stuck_unit == Some(mook));
    assert!(
        stuck_on_mook,
        "Mook at +8 px must carry Burt's planted SachelPackSticky"
    );
    assert!(
        app.world()
            .get::<crate::doodads::Mook>(mook)
            .is_some_and(|m| m.alive),
        "Mook must still be alive right after the satchel is planted"
    );

    run_for(&mut app, 1.15, PlayerInput::default());
    let mook_dead = app
        .world()
        .get::<crate::doodads::Mook>(mook)
        .is_none_or(|m| !m.alive);
    assert!(
        mook_dead,
        "Mook carrying Burt's planted satchel must die after 1 s fuse"
    );

    // 2) No Mook and no wall: no SachelPackSticky exists and buffs.punch is active.
    let mut app_punch = bro_app(37);
    run_for(&mut app_punch, 0.05, PlayerInput::default());
    step_app(
        &mut app_punch,
        PlayerInput {
            melee_just_pressed: true,
            ..Default::default()
        },
    );
    assert_eq!(
        app_punch
            .world_mut()
            .query::<&SachelPackSticky>()
            .iter(app_punch.world())
            .count(),
        0,
        "no SachelPackSticky may spawn when no Mook or wall is in front"
    );
    assert!(
        app_punch
            .world()
            .resource::<ActiveSpecialBuffs>()
            .punch
            .active,
        "buffs.punch must be active when melee falls back to punch"
    );

    // 3) Adjacent wall with no Mook: walk up to wall and plant a wall-stuck SachelPackSticky.
    let mut app_wall = bro_app(37);
    {
        let mut grid = app_wall.world_mut().resource_mut::<TerrainGrid>();
        grid.cells[1][4] = 2; // Brick wall in front of x = 48 (col 4 left face at x = 56).
    }
    let hp = TerrainHealth::from_grid(app_wall.world().resource::<TerrainGrid>());
    app_wall.insert_resource(hp);
    run_for(
        &mut app_wall,
        0.15,
        PlayerInput {
            move_x: 1.0,
            ..Default::default()
        },
    );
    step_app(
        &mut app_wall,
        PlayerInput {
            melee_just_pressed: true,
            ..Default::default()
        },
    );
    assert!(
        app_wall
            .world_mut()
            .query::<&SachelPackSticky>()
            .iter(app_wall.world())
            .any(|s| s.is_wall_stuck()),
        "melee facing an adjacent wall must plant a wall-stuck SachelPackSticky"
    );
    assert!(
        app_wall
            .world()
            .resource::<ActiveSpecialBuffs>()
            .burt_brommer
            .plant_cooldown
            > 0.4,
        "planting a satchel must set the 0.5 s cooldown"
    );
}

#[test]
fn tank_bro_rocket_leaves_a_growing_blast() {
    let mut app = bro_app(33);
    // Keep indestructible steel under Tank Bro's spawn (cols 0..=4) so the 72 px
    // blast at +70 px doesn't drop him through the 1-row test floor into the pit.
    {
        let mut grid = app.world_mut().resource_mut::<TerrainGrid>();
        grid.cells[0][..=4].fill(13);
    }
    let hp = TerrainHealth::from_grid(app.world().resource::<TerrainGrid>());
    app.insert_resource(hp);
    run_for(&mut app, 0.05, PlayerInput::default());

    let hero_feet = player_state(&mut app).0;
    // Rocket spawns at (hero.x + 16, hero.y + 13), flies at vx=90 for life=0.6 s -> impact ~ hero.x + 70.
    let expected_impact_x = hero_feet.x + 16.0 + 90.0 * 0.6;
    let mook = spawn_mook(
        &mut app,
        Vec2::new(expected_impact_x + 68.0, hero_feet.y),
        5,
    );

    // Fire 1st rocket.
    step_app(
        &mut app,
        PlayerInput {
            fire_held: true,
            fire_just_pressed: true,
            ..Default::default()
        },
    );
    let shots = bullets(&mut app);
    let rocket = shots
        .iter()
        .find(|(b, _)| b.def.class == "RocketTankbro")
        .expect("TankBro must fire a RocketTankbro");
    assert!(
        (rocket.0.vel.x - 90.0).abs() < 0.5,
        "RocketTankbro vx must be 90, got {}",
        rocket.0.vel.x
    );

    // Wait until the rocket dies and spawns a BazookaBlast; verify no 2nd shot fires before 1.1 s.
    let mut elapsed = 0.0_f32;
    let mut impact_time: Option<f32> = None;
    let mut second_shot_time: Option<f32> = None;
    let mut prev_rockets = 1usize;
    for _ in 0..90 {
        step_app(
            &mut app,
            PlayerInput {
                fire_held: true,
                ..Default::default()
            },
        );
        elapsed += 1.0 / 60.0;
        let cur_rockets = bullets(&mut app)
            .into_iter()
            .filter(|(b, _)| b.def.class == "RocketTankbro")
            .count();
        if cur_rockets > prev_rockets && second_shot_time.is_none() {
            second_shot_time = Some(elapsed);
        }
        prev_rockets = cur_rockets;
        if impact_time.is_none()
            && app
                .world_mut()
                .query::<&crate::player::bros::tank_bro::BazookaBlast>()
                .iter(app.world())
                .count()
                > 0
        {
            impact_time = Some(elapsed);
            break;
        }
    }
    let t_impact = impact_time.expect("RocketTankbro death must spawn a BazookaBlast");
    assert!(
        second_shot_time.is_none(),
        "must not fire a 2nd rocket before impact ({t_impact:.3} s), fired at {second_shot_time:?}"
    );

    // 0.05 s after impact: blast size is still 48 px (< 68 px), Mook must be alive.
    run_for(
        &mut app,
        0.05,
        PlayerInput {
            fire_held: true,
            ..Default::default()
        },
    );
    elapsed += 0.05;
    assert!(
        app.world()
            .get::<crate::doodads::Mook>(mook)
            .is_some_and(|m| m.alive),
        "Mook at 68 px must still be alive 0.05 s after impact"
    );

    // 0.40 s after impact: blast grew 48 -> 56 -> 64 -> 72 px, Mook must be dead.
    for _ in 0..21 {
        step_app(
            &mut app,
            PlayerInput {
                fire_held: true,
                ..Default::default()
            },
        );
        elapsed += 1.0 / 60.0;
        let cur_rockets = bullets(&mut app)
            .into_iter()
            .filter(|(b, _)| b.def.class == "RocketTankbro")
            .count();
        if cur_rockets > prev_rockets && second_shot_time.is_none() {
            second_shot_time = Some(elapsed);
        }
        prev_rockets = cur_rockets;
    }
    let mook_dead = app
        .world()
        .get::<crate::doodads::Mook>(mook)
        .is_none_or(|m| !m.alive);
    assert!(
        mook_dead,
        "Mook at 68 px must be dead by 0.4 s after impact as BazookaBlast grows to 72 px"
    );

    // Continue holding Fire until 2nd shot arrives and verify cadence >= 1.1 s.
    for _ in 0..60 {
        if second_shot_time.is_some() {
            break;
        }
        step_app(
            &mut app,
            PlayerInput {
                fire_held: true,
                ..Default::default()
            },
        );
        elapsed += 1.0 / 60.0;
        let cur_rockets = bullets(&mut app)
            .into_iter()
            .filter(|(b, _)| b.def.class == "RocketTankbro")
            .count();
        if cur_rockets > prev_rockets {
            second_shot_time = Some(elapsed);
            break;
        }
        prev_rockets = cur_rockets;
    }
    let t2 = second_shot_time.expect("2nd rocket must fire when holding Fire");
    assert!(
        t2 >= 1.08,
        "next TankBro rocket must fire no earlier than 1.1 s, got {t2:.4} s"
    );
}

#[test]
fn tank_bro_beacon_drops_the_tank_on_flat_ground() {
    let mut app = bro_app(33);
    run_for(&mut app, 0.05, PlayerInput::default());
    assert_eq!(
        player_ammo(&mut app),
        1,
        "TankBro starts with 1 special ammo"
    );

    step_app(
        &mut app,
        PlayerInput {
            special_just_pressed: true,
            ..Default::default()
        },
    );

    let mut last_beacon_x: Option<f32> = None;
    let mut landed = false;
    for _ in 0..240 {
        step_app(&mut app, PlayerInput::default());
        assert_eq!(
            app.world_mut()
                .query::<&BombardmentRocket>()
                .iter(app.world())
                .count(),
            0,
            "TankBro beacon must never spawn BombardmentRocket"
        );
        let mut bq = app
            .world_mut()
            .query_filtered::<&Transform, With<crate::player::bros::tank_bro::TankBeacon>>();
        if let Some(tf) = bq.iter(app.world()).next() {
            last_beacon_x = Some(tf.translation.x);
        }
        let mut tq = app
            .world_mut()
            .query::<(&crate::player::bros::tank_bro_tank::TankBroTank, &Transform)>();
        if let Some((tank, _)) = tq.iter(app.world()).next()
            && tank.grounded
        {
            landed = true;
            break;
        }
    }

    assert_eq!(
        player_ammo(&mut app),
        0,
        "throwing beacon spends 1 ammo (1 -> 0)"
    );
    let beacon_x = last_beacon_x.expect("TankBeacon grenade must have spawned");
    assert!(landed, "TankBroTank must drop and land on flat ground");

    let mut tq = app
        .world_mut()
        .query::<(&crate::player::bros::tank_bro_tank::TankBroTank, &Transform)>();
    let tanks: Vec<_> = tq
        .iter(app.world())
        .map(|(t, tf)| (t.grounded, tf.translation.truncate()))
        .collect();
    assert_eq!(tanks.len(), 1, "exactly one TankBroTank must land");
    let tank_feet = tanks[0].1 - Vec2::new(0.0, crate::player::bros::tank_bro_tank::TANK_OFFSET_Y);
    assert!(
        (tank_feet.x - beacon_x).abs() <= 5.0 * TILE,
        "tank must land within 5 columns of beacon (tank_x={}, beacon_x={beacon_x})",
        tank_feet.x
    );
    let grid = app.world().resource::<TerrainGrid>();
    assert!(
        !crate::terrain::collides_solid_centered(
            grid,
            tank_feet + Vec2::new(0.0, 14.0),
            Vec2::new(11.0, 13.5),
        ),
        "landed tank must not sit inside solid cells (tank_feet={tank_feet:?})"
    );
}

#[test]
fn tank_bro_enters_drives_fires_and_leaves() {
    let mut app = bro_app(33);
    run_for(&mut app, 0.05, PlayerInput::default());

    // Call in the tank and wait for it to land.
    step_app(
        &mut app,
        PlayerInput {
            special_just_pressed: true,
            ..Default::default()
        },
    );
    let mut tank_entity = None;
    for _ in 0..240 {
        step_app(&mut app, PlayerInput::default());
        let mut tq = app
            .world_mut()
            .query::<(Entity, &crate::player::bros::tank_bro_tank::TankBroTank)>();
        if let Some((e, t)) = tq.iter(app.world()).next()
            && t.grounded
        {
            tank_entity = Some(e);
            break;
        }
    }
    let tank_e = tank_entity.expect("tank must land");

    // Walk hero over next to the tank.
    for _ in 0..180 {
        let tank_x = app.world().get::<Transform>(tank_e).unwrap().translation.x;
        let hero_x = player_state(&mut app).0.x;
        let dx = tank_x - hero_x;
        if dx.abs() <= 8.0 {
            break;
        }
        step_app(
            &mut app,
            PlayerInput {
                move_x: dx.signum(),
                ..Default::default()
            },
        );
    }

    // Melee next to the tank sets piloting.
    step_app(
        &mut app,
        PlayerInput {
            melee_just_pressed: true,
            ..Default::default()
        },
    );
    assert_eq!(
        buffs(&app).tank_bro.piloting,
        Some(tank_e),
        "Melee next to the tank must set piloting"
    );

    // Hold Right for 1 s: tank moves 40..=80 px and hero moves with it.
    let tank_x0 = app.world().get::<Transform>(tank_e).unwrap().translation.x;
    run_for(
        &mut app,
        1.0,
        PlayerInput {
            move_x: 1.0,
            ..Default::default()
        },
    );
    let tank_x1 = app.world().get::<Transform>(tank_e).unwrap().translation.x;
    let hero_x1 = player_state(&mut app).0.x;
    let moved = tank_x1 - tank_x0;
    assert!(
        (40.0..=80.0).contains(&moved),
        "Right for 1 s must move the tank 40..=80 px, got {moved:.2}"
    );
    assert!(
        (hero_x1 - tank_x1).abs() <= 4.0,
        "hero must move with the tank (hero_x={hero_x1}, tank_x={tank_x1})"
    );

    // Fire spawns one TankShell with velocity (135, 135).
    let mut shell_vel: Option<Vec2> = None;
    for i in 0..45 {
        step_app(
            &mut app,
            PlayerInput {
                fire_just_pressed: i == 0,
                fire_held: i == 0,
                ..Default::default()
            },
        );
        let mut sq = app
            .world_mut()
            .query_filtered::<&Bullet, With<crate::player::bros::tank_bro_tank::TankShell>>();
        let shells: Vec<_> = sq.iter(app.world()).collect();
        if !shells.is_empty() {
            assert_eq!(shells.len(), 1, "Fire must spawn exactly one TankShell");
            shell_vel = Some(shells[0].vel);
            break;
        }
    }
    let sv = shell_vel.expect("Fire while piloting must spawn a TankShell");
    assert!(
        (sv.x - 135.0).abs() < 1.0 && (sv.y - 135.0).abs() < 1.0,
        "TankShell velocity must be (135, 135), got {sv:?}"
    );

    // Special switches gun (costs no ammo), then Fire spawns a cannon rocket with vx = 44.
    let ammo_before = player_ammo(&mut app);
    step_app(
        &mut app,
        PlayerInput {
            special_just_pressed: true,
            ..Default::default()
        },
    );
    assert_eq!(
        player_ammo(&mut app),
        ammo_before,
        "switching tank gun must cost no ammo"
    );
    run_for(&mut app, 0.75, PlayerInput::default());

    let mut cannon_vx: Option<f32> = None;
    for i in 0..60 {
        step_app(
            &mut app,
            PlayerInput {
                fire_just_pressed: i == 0,
                fire_held: i == 0,
                ..Default::default()
            },
        );
        let shots = bullets(&mut app);
        if let Some((b, _)) = shots.iter().find(|(b, _)| b.def.class == "RocketMassive") {
            cannon_vx = Some(b.vel.x);
            break;
        }
    }
    let cvx = cannon_vx.expect("Special then Fire must spawn a RocketMassive cannon shot");
    assert!(
        (cvx - 44.0).abs() < 1.0,
        "Tank cannon rocket vx must be 44 (prefab cannonFireSpeed), got {cvx}"
    );

    // Melee again clears piloting; hero has vy = 130 above the tank.
    let tank_feet_before = app
        .world()
        .get::<Transform>(tank_e)
        .unwrap()
        .translation
        .truncate()
        - Vec2::new(0.0, crate::player::bros::tank_bro_tank::TANK_OFFSET_Y);
    step_app(
        &mut app,
        PlayerInput {
            melee_just_pressed: true,
            ..Default::default()
        },
    );
    assert!(
        buffs(&app).tank_bro.piloting.is_none(),
        "Melee after >= 0.2 s must clear piloting"
    );
    let (hero, hero_feet) = player_full(&mut app);
    assert!(
        (hero.vel.y - 130.0).abs() < 2.0,
        "leaving the tank must eject hero with vy = 130, got {}",
        hero.vel.y
    );
    assert!(
        hero_feet.y >= tank_feet_before.y + 28.0,
        "hero must appear above the tank (hero_y={}, tank_y={})",
        hero_feet.y,
        tank_feet_before.y
    );
}

#[test]
fn tank_bro_tank_stays_after_its_owner_dies() {
    let mut app = bro_app(33);
    run_for(&mut app, 0.05, PlayerInput::default());

    step_app(
        &mut app,
        PlayerInput {
            special_just_pressed: true,
            ..Default::default()
        },
    );
    let mut landed = false;
    for _ in 0..240 {
        step_app(&mut app, PlayerInput::default());
        let mut tq = app
            .world_mut()
            .query::<&crate::player::bros::tank_bro_tank::TankBroTank>();
        if let Some(t) = tq.iter(app.world()).next()
            && t.grounded
        {
            landed = true;
            break;
        }
    }
    assert!(landed, "pilotless tank must land");

    // Kill Tank Bro.
    let pe = app
        .world_mut()
        .query_filtered::<Entity, With<Player>>()
        .single(app.world())
        .unwrap();
    {
        let mut life = app.world_mut().get_mut::<PlayerLife>(pe).unwrap();
        life.dead = true;
        life.timer = 1.8;
        life.hit_applied = false;
    }

    // 1 s after death, pilotless tank must still exist.
    run_for(&mut app, 1.0, PlayerInput::default());
    assert_eq!(
        app.world_mut()
            .query::<&crate::player::bros::tank_bro_tank::TankBroTank>()
            .iter(app.world())
            .count(),
        1,
        "pilotless tank must still exist 1 s after Tank Bro dies"
    );

    // Switching to another bro removes it.
    app.world_mut().resource_mut::<ActiveBroDef>().0 = bro_defs::BROS[0];
    step_app(&mut app, PlayerInput::default());
    assert_eq!(
        app.world_mut()
            .query::<&crate::player::bros::tank_bro_tank::TankBroTank>()
            .iter(app.world())
            .count(),
        0,
        "switching to another bro must remove the TankBroTank"
    );
}

fn assert_all_nested_buffs_default(b: &ActiveSpecialBuffs, ctx_label: &str) {
    assert_eq!(b.punch, Default::default(), "{ctx_label}: punch");
    assert_eq!(
        b.van_damme_kick,
        Default::default(),
        "{ctx_label}: van_damme_kick"
    );
    assert_eq!(b.bronan, Default::default(), "{ctx_label}: bronan");
    assert_eq!(b.ripbro, Default::default(), "{ctx_label}: ripbro");
    assert_eq!(b.time_bro, Default::default(), "{ctx_label}: time_bro");
    assert_eq!(
        b.broniversal,
        Default::default(),
        "{ctx_label}: broniversal"
    );
    assert_eq!(b.broddock, Default::default(), "{ctx_label}: broddock");
    assert_eq!(b.cherry, Default::default(), "{ctx_label}: cherry");
    assert_eq!(b.bro_max, Default::default(), "{ctx_label}: bro_max");
    assert_eq!(b.the_brode, Default::default(), "{ctx_label}: the_brode");
    assert_eq!(
        b.double_bro_seven,
        Default::default(),
        "{ctx_label}: double_bro_seven"
    );
    assert_eq!(b.brodator, Default::default(), "{ctx_label}: brodator");
    assert_eq!(b.brocketeer, Default::default(), "{ctx_label}: brocketeer");
    assert_eq!(b.broheart, Default::default(), "{ctx_label}: broheart");
    assert_eq!(
        b.brofessional,
        Default::default(),
        "{ctx_label}: brofessional"
    );
    assert_eq!(b.broden, Default::default(), "{ctx_label}: broden");
    assert_eq!(b.brolander, Default::default(), "{ctx_label}: brolander");
    assert_eq!(
        b.dirty_brory,
        Default::default(),
        "{ctx_label}: dirty_brory"
    );
    assert_eq!(b.tank_bro, Default::default(), "{ctx_label}: tank_bro");
    assert_eq!(b.bro_lee, Default::default(), "{ctx_label}: bro_lee");
    assert_eq!(b.xebro, Default::default(), "{ctx_label}: xebro");
    assert_eq!(
        b.demolition_bro,
        Default::default(),
        "{ctx_label}: demolition_bro"
    );
    assert_eq!(
        b.burt_brommer,
        Default::default(),
        "{ctx_label}: burt_brommer"
    );
    assert_eq!(
        b.seth_brondle,
        Default::default(),
        "{ctx_label}: seth_brondle"
    );
    assert_eq!(b.broffy, Default::default(), "{ctx_label}: broffy");
    assert_eq!(b.desperabro, Default::default(), "{ctx_label}: desperabro");
    assert_eq!(
        b.broney_ross,
        Default::default(),
        "{ctx_label}: broney_ross"
    );
    assert_eq!(
        b.lee_broxmas,
        Default::default(),
        "{ctx_label}: lee_broxmas"
    );
    assert_eq!(
        b.bronnar_jensen,
        Default::default(),
        "{ctx_label}: bronnar_jensen"
    );
    assert_eq!(b.bro_caesar, Default::default(), "{ctx_label}: bro_caesar");
    assert_eq!(
        b.broc_snipes,
        Default::default(),
        "{ctx_label}: broc_snipes"
    );
    assert_eq!(b.toll_broad, Default::default(), "{ctx_label}: toll_broad");
}

#[test]
fn bro_switch_during_action_leaves_no_stray_entity_or_lock() {
    use crate::player::bros::brodator::BrodatorTargeting;
    use crate::player::bros::burt_brommer::{BurtMark, BurtReticle};
    use crate::player::bros::desperabro::BandMember;
    use crate::player::bros::electric_zap::ElectricZap;
    use crate::player::bros::flame_wall::MatildaTarget;
    use crate::player::bros::tank_bro_tank::TankBroTank;

    for id in 17..=47 {
        for (action_name, trigger) in [
            (
                "special",
                PlayerInput {
                    special_just_pressed: true,
                    ..Default::default()
                },
            ),
            (
                "melee",
                PlayerInput {
                    melee_just_pressed: true,
                    ..Default::default()
                },
            ),
        ] {
            let mut app = bro_app(id);
            run_for(&mut app, 0.05, PlayerInput::default());
            // Ensure bros that start at 0 ammo (Brolander id 31) can trigger their special.
            let pe = app
                .world_mut()
                .query_filtered::<Entity, With<Player>>()
                .single(app.world())
                .unwrap();
            if app.world().get::<Player>(pe).unwrap().special_ammo == 0 {
                app.world_mut().get_mut::<Player>(pe).unwrap().special_ammo = 1;
            }
            // Place a nearby living Mook so targeting/mark/zap specials also spawn their entities.
            spawn_mook(&mut app, Vec2::new(88.0, 8.0), 40);

            run_for(&mut app, 0.3, trigger);

            // Switch to Rambro (0) through ActiveBroDef and settle for 0.2 s.
            app.world_mut().resource_mut::<ActiveBroDef>().0 = bro_defs::BROS[0];
            run_for(&mut app, 0.2, PlayerInput::default());

            let label = format!(
                "bro {id} ({}) during {action_name}",
                bro_defs::BROS[id].name
            );
            assert_all_nested_buffs_default(buffs(&app), &label);
            assert!(
                !crate::player::bros::input_locked(0, buffs(&app)),
                "{label}: input_locked(0) must be false"
            );
            assert!(
                !buffs(&app).hides_player(),
                "{label}: hides_player() must be false"
            );

            // Hero visibility and sprite alpha must never be stuck hidden.
            let vis = app.world().get::<Visibility>(pe).copied();
            assert_ne!(
                vis,
                Some(Visibility::Hidden),
                "{label}: hero Visibility must not be Hidden"
            );
            let color = app.world().get::<Sprite>(pe).unwrap().color;
            assert!(
                color.alpha() > 0.0,
                "{label}: hero Sprite color must not be invisible ({color:?})"
            );

            assert_eq!(
                app.world_mut()
                    .query::<&BroveheartSword>()
                    .iter(app.world())
                    .count(),
                0,
                "{label}: stray BroveheartSword"
            );
            assert_eq!(
                app.world_mut()
                    .query::<&ElectricZap>()
                    .iter(app.world())
                    .count(),
                0,
                "{label}: stray ElectricZap"
            );
            assert_eq!(
                app.world_mut()
                    .query::<&FlameWallExplosion>()
                    .iter(app.world())
                    .count(),
                0,
                "{label}: stray FlameWallExplosion"
            );
            assert_eq!(
                app.world_mut()
                    .query::<&BandMember>()
                    .iter(app.world())
                    .count(),
                0,
                "{label}: stray BandMember"
            );
            assert_eq!(
                app.world_mut()
                    .query::<&RevivedAlly>()
                    .iter(app.world())
                    .count(),
                0,
                "{label}: stray RevivedAlly"
            );
            assert_eq!(
                app.world_mut()
                    .query::<&BrodatorTargeting>()
                    .iter(app.world())
                    .count(),
                0,
                "{label}: stray BrodatorTargeting"
            );
            assert_eq!(
                app.world_mut()
                    .query::<&MatildaTarget>()
                    .iter(app.world())
                    .count(),
                0,
                "{label}: stray MatildaTarget"
            );
            assert_eq!(
                app.world_mut()
                    .query::<&RemoteControlCar>()
                    .iter(app.world())
                    .count(),
                0,
                "{label}: stray RemoteControlCar"
            );
            assert_eq!(
                app.world_mut()
                    .query::<&BurtReticle>()
                    .iter(app.world())
                    .count(),
                0,
                "{label}: stray BurtReticle"
            );
            assert_eq!(
                app.world_mut()
                    .query::<&BurtMark>()
                    .iter(app.world())
                    .count(),
                0,
                "{label}: stray BurtMark"
            );
            assert_eq!(
                app.world_mut()
                    .query::<&TankBroTank>()
                    .iter(app.world())
                    .count(),
                0,
                "{label}: stray TankBroTank"
            );
        }
    }
}

#[test]
fn bro_switch_while_piloting_the_tank_frees_the_hero() {
    use crate::player::bros::tank_bro_tank::TankBroTank;

    let mut app = bro_app(33);
    run_for(&mut app, 0.05, PlayerInput::default());

    // Call in Tank Bro's tank and wait for it to land.
    step_app(
        &mut app,
        PlayerInput {
            special_just_pressed: true,
            ..Default::default()
        },
    );
    let mut tank_x = None;
    for _ in 0..240 {
        step_app(&mut app, PlayerInput::default());
        let mut tq = app.world_mut().query::<(&TankBroTank, &Transform)>();
        if let Some((t, tf)) = tq.iter(app.world()).next()
            && t.grounded
        {
            tank_x = Some(tf.translation.x);
            break;
        }
    }
    let tx = tank_x.expect("TankBroTank must spawn and land");

    // Walk into boarding range of the tank, then press Melee to pilot it.
    for _ in 0..120 {
        let px = player_state(&mut app).0.x;
        if (px - tx).abs() <= 10.0 {
            break;
        }
        let dir = if tx > px { 1.0 } else { -1.0 };
        step_app(
            &mut app,
            PlayerInput {
                move_x: dir,
                ..Default::default()
            },
        );
    }
    step_app(
        &mut app,
        PlayerInput {
            melee_just_pressed: true,
            ..Default::default()
        },
    );
    run_for(&mut app, 0.1, PlayerInput::default());
    assert!(
        buffs(&app).tank_bro.piloting.is_some(),
        "Tank Bro must be piloting the tank before the switch"
    );

    // Switch to Rambro (0) while piloting.
    app.world_mut().resource_mut::<ActiveBroDef>().0 = bro_defs::BROS[0];
    run_for(&mut app, 0.1, PlayerInput::default());

    assert_eq!(
        app.world_mut()
            .query::<&TankBroTank>()
            .iter(app.world())
            .count(),
        0,
        "switching away from Tank Bro while piloting must despawn TankBroTank"
    );
    assert!(
        buffs(&app).tank_bro.piloting.is_none(),
        "piloting state must be cleared after bro switch"
    );
    assert!(
        !crate::player::bros::input_locked(0, buffs(&app)),
        "Rambro must not be input-locked after switching out of the tank"
    );

    let pe = app
        .world_mut()
        .query_filtered::<Entity, With<Player>>()
        .single(app.world())
        .unwrap();
    assert_ne!(
        app.world().get::<Visibility>(pe).copied(),
        Some(Visibility::Hidden),
        "new hero must be visible after switching out of the tank"
    );
    assert!(
        app.world().get::<Sprite>(pe).unwrap().color.alpha() > 0.0,
        "new hero sprite must not be transparent after switching out of the tank"
    );

    // Holding Right must move the new hero freely.
    let x_before = player_state(&mut app).0.x;
    run_for(
        &mut app,
        0.3,
        PlayerInput {
            move_x: 1.0,
            ..Default::default()
        },
    );
    let x_after = player_state(&mut app).0.x;
    assert!(
        x_after > x_before + 10.0,
        "holding Right after leaving tank via bro switch must move hero right (before={x_before}, after={x_after})"
    );
}

#[test]
fn teleports_never_end_in_solid_cells() {
    use crate::terrain::collides_solid_centered;

    fn wall_app(id: usize, wall_thick: usize) -> App {
        let mut app = bro_app(id);
        {
            let mut grid = app.world_mut().resource_mut::<TerrainGrid>();
            grid.width = 24;
            grid.height = 12;
            grid.cells = vec![vec![0; grid.width]; grid.height];
            grid.back = vec![vec![0; grid.width]; grid.height];
            // Solid floor across row 0 (top Y = 8).
            for cell in &mut grid.cells[0][..] {
                *cell = 2;
            }
            // Indestructible wall of `wall_thick` cells right in front of the hero
            // (hero spawns at col 3 = x 48; wall occupies cols 4..4+wall_thick, rows 1..=6).
            for row in &mut grid.cells[1..=6] {
                row[4..(4 + wall_thick)].fill(2);
            }
            let hp = TerrainHealth::from_grid(&grid);
            app.insert_resource(hp);
        }
        run_for(&mut app, 0.05, PlayerInput::default());
        app
    }

    fn assert_feet_clear(app: &mut App, id: usize, wall_thick: usize, mode: &str) {
        let feet = player_state(app).0;
        let grid = app.world().resource::<TerrainGrid>();
        let overlaps =
            collides_solid_centered(grid, feet + Vec2::new(0.0, TERRAIN_HALF.y), TERRAIN_HALF);
        assert!(
            !overlaps,
            "bro {id} ({}) {mode} against {wall_thick}-cell wall ended inside solid terrain at feet={feet:?}",
            bro_defs::BROS[id].name
        );
    }

    for &thick in &[1usize, 2, 4, 6] {
        // 24: TheBrode — Five-Point Palm lunge special.
        {
            let mut app = wall_app(24, thick);
            run_for(
                &mut app,
                0.6,
                PlayerInput {
                    special_just_pressed: true,
                    move_x: 1.0,
                    ..Default::default()
                },
            );
            assert_feet_clear(&mut app, 24, thick, "Five-Point Palm lunge");
        }

        // 29: Brofessional — stealth teleport melee.
        {
            let mut app = wall_app(29, thick);
            run_for(
                &mut app,
                0.8,
                PlayerInput {
                    melee_just_pressed: true,
                    move_x: 1.0,
                    ..Default::default()
                },
            );
            assert_feet_clear(&mut app, 29, thick, "stealth teleport melee");
        }

        // 30: Broden — (a) double-Down teleport, (b) impale dash special.
        {
            let mut app = wall_app(30, thick);
            run_for(
                &mut app,
                0.04,
                PlayerInput {
                    move_y: -1.0,
                    ..Default::default()
                },
            );
            run_for(&mut app, 0.04, PlayerInput::default());
            run_for(
                &mut app,
                0.04,
                PlayerInput {
                    move_y: -1.0,
                    ..Default::default()
                },
            );
            run_for(&mut app, 0.9, PlayerInput::default());
            assert_feet_clear(&mut app, 30, thick, "double-Down teleport");
        }
        {
            let mut app = wall_app(30, thick);
            run_for(
                &mut app,
                0.8,
                PlayerInput {
                    special_just_pressed: true,
                    move_x: 1.0,
                    ..Default::default()
                },
            );
            assert_feet_clear(&mut app, 30, thick, "impale dash special");
        }

        // 34: BroLee — (a) Dragon Kick special, (b) airborne right air-dash melee.
        {
            let mut app = wall_app(34, thick);
            run_for(
                &mut app,
                0.9,
                PlayerInput {
                    special_just_pressed: true,
                    move_x: 1.0,
                    ..Default::default()
                },
            );
            assert_feet_clear(&mut app, 34, thick, "Dragon Kick special");
        }
        {
            let mut app = wall_app(34, thick);
            run_for(
                &mut app,
                0.15,
                PlayerInput {
                    jump_just_pressed: true,
                    jump_button_just_pressed: true,
                    jump_held: true,
                    ..Default::default()
                },
            );
            run_for(
                &mut app,
                0.6,
                PlayerInput {
                    melee_just_pressed: true,
                    move_x: 1.0,
                    ..Default::default()
                },
            );
            assert_feet_clear(&mut app, 34, thick, "air-dash melee");
        }

        // 38: SethBrondle — TeleFrag special blink.
        {
            let mut app = wall_app(38, thick);
            run_for(
                &mut app,
                0.6,
                PlayerInput {
                    special_just_pressed: true,
                    move_x: 1.0,
                    ..Default::default()
                },
            );
            assert_feet_clear(&mut app, 38, thick, "TeleFrag special");
        }
    }
}

#[test]
fn chasm_fall_kills_hero_even_during_slam_or_quickening() {
    // 1) Bronan (17) mid-slam falling below `-TILE * 3.0` must die and deduct a life.
    {
        let mut app = bro_app(17);
        attach_life_system(&mut app, 2);
        run_for(&mut app, 0.05, PlayerInput::default());
        app.world_mut()
            .resource_mut::<ActiveSpecialBuffs>()
            .bronan
            .slam = crate::player::bros::bronan::SlamPhase::ReadyForBlast;
        let pe = app
            .world_mut()
            .query_filtered::<Entity, With<Player>>()
            .single(app.world())
            .unwrap();
        app.world_mut()
            .get_mut::<Transform>(pe)
            .unwrap()
            .translation
            .y = -TILE * 3.5 + SPRITE_OFFSET_Y;

        step_app(&mut app, PlayerInput::default());

        let life = app.world().get::<PlayerLife>(pe).unwrap();
        assert!(life.dead, "Bronan falling into chasm mid-slam must die");
        assert!(
            life.hit_applied,
            "Bronan chasm death must deduct a life (no slam death-intercept softlock)"
        );
        assert_eq!(app.world().resource::<PlayerLives>().0, 1);
        assert_eq!(
            buffs(&app).bronan.slam,
            crate::player::bros::bronan::SlamPhase::Idle,
            "chasm death must clear active slam state"
        );
    }

    // 2) Bro Caesar (44) mid-slam falling below `-TILE * 3.0` must die and deduct a life.
    {
        let mut app = bro_app(44);
        attach_life_system(&mut app, 2);
        run_for(&mut app, 0.05, PlayerInput::default());
        app.world_mut()
            .resource_mut::<ActiveSpecialBuffs>()
            .bro_caesar
            .slam = crate::player::bros::bronan::SlamPhase::Leaping;
        let pe = app
            .world_mut()
            .query_filtered::<Entity, With<Player>>()
            .single(app.world())
            .unwrap();
        app.world_mut()
            .get_mut::<Transform>(pe)
            .unwrap()
            .translation
            .y = -TILE * 3.5 + SPRITE_OFFSET_Y;

        step_app(&mut app, PlayerInput::default());

        let life = app.world().get::<PlayerLife>(pe).unwrap();
        assert!(life.dead, "Bro Caesar falling into chasm mid-slam must die");
        assert!(
            life.hit_applied,
            "Bro Caesar chasm death must deduct a life (no slam death-intercept softlock)"
        );
        assert_eq!(app.world().resource::<PlayerLives>().0, 1);
        assert_eq!(
            buffs(&app).bro_caesar.slam,
            crate::player::bros::bronan::SlamPhase::Idle,
            "chasm death must clear Bro Caesar's active slam state"
        );
    }

    // 3) Brolander (31) with >= 2 Quickening charges falling below `-TILE * 3.0`
    //    must die and deduct a life instead of resurrecting in the bottomless pit.
    {
        let mut app = bro_app(31);
        attach_life_system(&mut app, 2);
        run_for(&mut app, 0.05, PlayerInput::default());
        let pe = app
            .world_mut()
            .query_filtered::<Entity, With<Player>>()
            .single(app.world())
            .unwrap();
        app.world_mut().get_mut::<Player>(pe).unwrap().special_ammo = 2;
        app.world_mut()
            .get_mut::<Transform>(pe)
            .unwrap()
            .translation
            .y = -TILE * 3.5 + SPRITE_OFFSET_Y;

        step_app(&mut app, PlayerInput::default());

        let life = app.world().get::<PlayerLife>(pe).unwrap();
        assert!(
            life.dead,
            "Brolander falling into chasm with 2 charges must stay dead"
        );
        assert!(
            life.hit_applied,
            "Brolander chasm death must deduct a life rather than resurrecting in pit"
        );
        assert_eq!(app.world().resource::<PlayerLives>().0, 1);
    }
}

#[test]
fn bro_lee_special_on_ladder_during_knife_does_not_softlock() {
    let mut app = bro_app(34);
    run_for(&mut app, 0.05, PlayerInput::default());
    // Place a vertical ladder column at the hero's column so Bro Lee stays on the ladder.
    let hero_col = (player_state(&mut app).0.x / TILE).round() as usize;
    {
        let mut grid = app.world_mut().resource_mut::<TerrainGrid>();
        for row in &mut grid.back[1..=5] {
            row[hero_col] = 5;
        }
    }
    let pe = app
        .world_mut()
        .query_filtered::<Entity, With<Player>>()
        .single(app.world())
        .unwrap();
    {
        let mut p = app.world_mut().get_mut::<Player>(pe).unwrap();
        p.on_ladder = true;
        p.grounded = false;
        p.wall_dir = 0;
    }
    {
        let mut b = app.world_mut().resource_mut::<ActiveSpecialBuffs>();
        b.rambro_knife_active = true;
        b.rambro_knife_frame = 1;
        b.rambro_knife_counter = 0.0;
    }

    let ammo_before = player_ammo(&mut app);
    step_app(
        &mut app,
        PlayerInput {
            special_just_pressed: true,
            ..Default::default()
        },
    );

    assert!(
        !buffs(&app).bro_lee.special_active,
        "Bro Lee must not enter special_active from a ladder while knife melee is active"
    );
    assert!(
        !crate::player::bros::input_locked(34, buffs(&app)),
        "Bro Lee must not become input-locked (softlocked) after pressing Special on ladder during knife"
    );
    assert_eq!(
        player_ammo(&mut app),
        ammo_before,
        "special ammo must not be consumed when knife blocks ladder special"
    );

    // Let the knife animation finish and verify input remains unlocked and movement works.
    run_for(&mut app, 0.4, PlayerInput::default());
    assert!(!buffs(&app).bro_lee.special_active);
    assert!(!crate::player::bros::input_locked(34, buffs(&app)));
}

#[test]
fn every_bro_stays_visible_with_his_gun_while_climbing_a_ladder() {
    for def in bro_defs::BROS {
        let mut app = bro_app(def.id);
        run_for(&mut app, 0.05, PlayerInput::default());
        let hero_col = (player_state(&mut app).0.x / TILE).round() as usize;
        {
            let mut grid = app.world_mut().resource_mut::<TerrainGrid>();
            for row in &mut grid.cells[1..=5] {
                row[hero_col] = 6;
            }
        }
        let mut seen = std::collections::BTreeSet::new();
        for _ in 0..24 {
            run_for(&mut app, 1.0 / 60.0, hold(true, false, false, false));
            if !player_state(&mut app).2 {
                continue;
            }
            let world = app.world_mut();
            let rect = world
                .query_filtered::<&Sprite, With<Player>>()
                .single(world)
                .unwrap()
                .rect
                .unwrap();
            seen.insert((
                (rect.min.x / BODY_SIZE) as usize,
                (rect.min.y / BODY_SIZE) as usize,
            ));
            let gun = world
                .query_filtered::<&Visibility, With<GunVisual>>()
                .single(world)
                .unwrap();
            assert_ne!(*gun, Visibility::Hidden, "{} lost his gun", def.name);
        }
        // `AnimateClimbingLadder` with `useNewLadderClimbingFrames = 0`:
        // row 0, `frame % 4`. Row 5 is blank on some sheets.
        assert!(seen.len() > 1, "{} must animate: {seen:?}", def.name);
        assert!(
            seen.iter().all(|&(col, row)| row == 0 && col < 4),
            "{} climbs with frames {seen:?}",
            def.name
        );
    }
}

/// Bro `id` hanging in the middle of a six-tile ladder after a short climb.
fn ladder_app(id: usize) -> App {
    let mut app = bro_app(id);
    run_for(&mut app, 0.05, PlayerInput::default());
    let hero_col = (player_state(&mut app).0.x / TILE).round() as usize;
    for row in &mut app.world_mut().resource_mut::<TerrainGrid>().cells[1..=6] {
        row[hero_col] = 6;
    }
    run_for(&mut app, 0.25, hold(true, false, false, false));
    assert!(player_state(&mut app).2, "bro {id} must be on the ladder");
    app
}

/// Sprite cells and entity count per frame while hanging on a ladder.
fn ladder_trace(id: usize, input: PlayerInput) -> Vec<(usize, Option<Rect>, Option<Rect>)> {
    let mut app = ladder_app(id);
    give_special_ammo(&mut app);
    (0..30)
        .map(|frame| {
            let mut step = input;
            step.fire_just_pressed = input.fire_held && frame == 0;
            step.melee_just_pressed &= frame == 0;
            step.special_just_pressed &= frame == 0;
            // Charge weapons (Brobocop, Broddock) shoot on release.
            step.fire_held = input.fire_held && frame < 15;
            step_app(&mut app, step);
            let world = app.world_mut();
            let body = world
                .query_filtered::<&Sprite, With<Player>>()
                .single(world)
                .unwrap()
                .rect;
            let gun = world
                .query_filtered::<&Sprite, With<GunVisual>>()
                .single(world)
                .unwrap()
                .rect;
            (world.query::<Entity>().iter(world).count(), body, gun)
        })
        .collect()
}

#[test]
fn every_bro_can_use_his_primary_attack_on_a_ladder() {
    let silent: Vec<_> = bro_defs::BROS
        .iter()
        .filter(|def| {
            let fire = PlayerInput {
                fire_held: true,
                ..default()
            };
            ladder_trace(def.id, PlayerInput::default()) == ladder_trace(def.id, fire)
        })
        .map(|def| def.name)
        .collect();
    assert!(silent.is_empty(), "no ladder attack: {silent:?}");
}

#[test]
fn directional_combo_attack_jumps_off_the_ladder() {
    for id in [24, 34, 45] {
        let mut app = ladder_app(id);
        let climb = hold(true, false, false, false);
        let attack = PlayerInput {
            fire_held: true,
            fire_just_pressed: true,
            ..climb
        };
        run_for(&mut app, 0.05, attack);
        assert!(!player_state(&mut app).2, "bro {id} must leave the ladder");
    }
}

pub(super) fn press_melee() -> PlayerInput {
    PlayerInput {
        melee_just_pressed: true,
        ..default()
    }
}

pub(super) fn press_special() -> PlayerInput {
    PlayerInput {
        special_just_pressed: true,
        ..default()
    }
}

/// Brolander starts without charges.
pub(super) fn give_special_ammo(app: &mut App) {
    let world = app.world_mut();
    let mut player = world
        .query::<&mut Player>()
        .single_mut(world)
        .expect("one hero");
    player.special_ammo = player.special_ammo.max(1);
}

/// Presses `button` for one frame, then holds only `held`. Returns whether the
/// hero ever let go of the ladder within `seconds`.
fn leaves_ladder(app: &mut App, button: PlayerInput, held: PlayerInput, seconds: f32) -> bool {
    let press = PlayerInput {
        melee_just_pressed: button.melee_just_pressed,
        special_just_pressed: button.special_just_pressed,
        ..held
    };
    step_app(app, press);
    let mut left = !player_state(app).2;
    for _ in 0..(seconds * 60.0) as usize {
        step_app(app, held);
        left |= !player_state(app).2;
    }
    left
}

fn bros_leaving_the_ladder(button: PlayerInput) -> Vec<usize> {
    bro_defs::BROS
        .iter()
        .filter(|def| {
            let mut app = ladder_app(def.id);
            give_special_ammo(&mut app);
            leaves_ladder(&mut app, button, PlayerInput::default(), 1.0)
        })
        .map(|def| def.id)
        .collect()
}

#[test]
fn every_bro_can_melee_and_use_his_special_on_a_ladder() {
    // `PressHighFiveMelee` and `PressSpecial` never look at `ClimbingLadder`.
    for (name, button) in [("melee", press_melee()), ("special", press_special())] {
        let ignored: Vec<_> = bro_defs::BROS
            .iter()
            .filter(|def| {
                ladder_trace(def.id, PlayerInput::default()) == ladder_trace(def.id, button)
            })
            .map(|def| def.name)
            .collect();
        assert!(ignored.is_empty(), "no ladder {name}: {ignored:?}");
    }
}

#[test]
fn attacks_leave_the_ladder_only_where_the_original_does() {
    // Specials that set `actionState = Jumping`: Brade, Brochete, Bronan, Cherry,
    // The Brode, Brocketeer, Broden, Brolander, Bro Lee, Lee Broxmas, Bro Caesar,
    // and Broc Snipes. Ash's rampage walks him off the side, and Seth Brondle's
    // teleport lands next to the ladder.
    assert_eq!(
        bros_leaving_the_ladder(press_special()),
        [6, 13, 16, 17, 22, 24, 27, 30, 31, 34, 38, 42, 44, 45]
    );
    // Melee: Bronan's smash and Brofessional's teleport.
    assert_eq!(bros_leaving_the_ladder(press_melee()), [17, 29]);
}

#[test]
fn hero_keeps_climbing_during_melee() {
    // `RunMovement` checks `ClimbingLadder` before `doingMelee`.
    for def in bro_defs::BROS {
        // Air dashes and the teleport move the hero on their own. Bronan lets go
        // and grabs the ladder again with `yI = 0`.
        if [14, 17, 29, 34].contains(&def.id) {
            continue;
        }
        let climb = hold(true, false, false, false);
        let height = |button: PlayerInput| {
            let mut app = ladder_app(def.id);
            assert!(
                !leaves_ladder(&mut app, button, climb, 0.15),
                "{} fell off the ladder",
                def.name
            );
            player_state(&mut app).0.y
        };
        let (plain, melee) = (height(PlayerInput::default()), height(press_melee()));
        assert!(
            (plain - melee).abs() < 0.01,
            "{} climbs to {melee} with melee, {plain} without",
            def.name
        );
    }
}

#[test]
fn knife_spray_slows_the_climb_and_blocks_the_ladder_jump() {
    // `CalculateMovement` zeroes `xI`/`yI` during the spray, then
    // `RunClimbingLadder` restarts from `speed * 0.45`.
    for id in [16, 42] {
        let mut app = ladder_app(id);
        let start = player_state(&mut app).0.y;
        let climb = hold(true, false, false, false);
        leaves_ladder(&mut app, press_special(), climb, 0.25);
        let rise = player_state(&mut app).0.y - start;
        assert!((8.0..20.0).contains(&rise), "bro {id} rose {rise}");
        let jump = PlayerInput {
            jump_just_pressed: true,
            jump_button_just_pressed: true,
            jump_held: true,
            ..PlayerInput::default()
        };
        step_app(&mut app, jump);
        assert!(player_state(&mut app).2, "bro {id} must keep spraying");
    }
}

#[test]
fn directional_melee_air_dashes_off_the_ladder() {
    // `Nebro.PressHighFiveMelee` and `BroLee.PressHighFiveMelee`.
    for id in [14, 34] {
        for held in [
            hold(true, false, false, false),
            hold(false, true, false, false),
            hold(false, false, true, false),
            hold(false, false, false, true),
        ] {
            let mut app = ladder_app(id);
            let press = PlayerInput {
                melee_just_pressed: true,
                ..held
            };
            step_app(&mut app, press);
            step_app(&mut app, held);
            assert!(
                !player_state(&mut app).2,
                "bro {id} must dash off with ({}, {})",
                held.move_x,
                held.move_y
            );
            let dashing = match id {
                14 => buffs(&app).anderbro_airdash_dir != AirDashDir::None,
                _ => buffs(&app).bro_lee.airdash.time > 0.0,
            };
            assert!(dashing, "bro {id} must be in the air dash");
        }
    }
}

#[test]
fn bronan_smashes_off_the_ladder_but_holding_up_keeps_him_on_it() {
    let mut app = ladder_app(17);
    step_app(&mut app, press_melee());
    step_app(&mut app, PlayerInput::default());
    assert!(!player_state(&mut app).2, "`actionState = Jumping`");
    assert!(buffs(&app).bronan.smash.smashing);

    // `RunMovement` grabs the ladder again before it looks at the melee.
    let mut app = ladder_app(17);
    let climb = hold(true, false, false, false);
    assert!(!leaves_ladder(&mut app, press_melee(), climb, 0.1));
    assert!(buffs(&app).bronan.smash.smashing);
    // `PerformSmashAttack` belongs to `RunMelee`, which a ladder skips.
    for _ in 0..12 {
        let pos = player_state(&mut app).0;
        let mook = spawn_mook(&mut app, pos + Vec2::new(8.0, 0.0), 50);
        step_app(&mut app, climb);
        let hp = app
            .world()
            .get::<crate::doodads::MookExtra>(mook)
            .unwrap()
            .hp;
        assert_eq!(hp, 50, "no smash hit on the ladder");
        app.world_mut().entity_mut(mook).despawn();
    }
}

#[test]
fn cherry_kick_bounces_her_off_the_ladder_when_it_connects() {
    let mut app = ladder_app(22);
    let pos = player_state(&mut app).0;
    spawn_mook(&mut app, pos + Vec2::new(10.0, 0.0), 1);
    assert!(leaves_ladder(
        &mut app,
        press_melee(),
        PlayerInput::default(),
        1.0
    ));
}

#[test]
fn ash_saws_in_place_on_a_ladder_instead_of_the_falling_slam() {
    // `AnimateCustomMelee` runs `PerformChainsawMelee` once on frame 5. The slam
    // (`PerformJumpingChainsawMelee`) belongs to `RunMelee`, which a ladder skips.
    let mut app = ladder_app(13);
    let sawing = PlayerInput {
        melee_held: true,
        ..default()
    };
    step_app(
        &mut app,
        PlayerInput {
            melee_just_pressed: true,
            ..sawing
        },
    );
    let mut strikes = std::collections::BTreeMap::new();
    for _ in 0..60 {
        step_app(&mut app, sawing);
        let world = app.world_mut();
        for (entity, bullet) in world.query::<(Entity, &Bullet)>().iter(world) {
            strikes.insert(entity, bullet.vel);
        }
    }
    assert_eq!(strikes.into_values().collect::<Vec<_>>(), [Vec2::ZERO]);
}

#[test]
fn every_bro_stays_visible_during_melee() {
    let root = crate::assets::local_assets_dir().join("bros");
    let mut invisible = Vec::new();
    for def in bro_defs::BROS {
        // Frame 8 of Brofessional's teleport is blank in the original sheet too.
        if def.id == 29 {
            continue;
        }
        let Ok((width, _, pixels)) =
            crate::assets::read_rgba_file(&root.join(format!("{}_body.rgba", def.id)))
        else {
            return; // assets/local is a gitignored local cache
        };
        let blank = |rect: Rect| {
            (rect.min.y as usize..rect.max.y as usize).all(|y| {
                (rect.min.x as usize..rect.max.x as usize)
                    .all(|x| pixels[(y * width as usize + x) * 4 + 3] == 0)
            })
        };
        if ladder_trace(def.id, press_melee())
            .iter()
            .any(|(_, body, _)| blank(body.unwrap()))
        {
            invisible.push(def.name);
        }
    }
    assert!(invisible.is_empty(), "blank melee frames: {invisible:?}");
}

#[test]
fn melee_types_match_the_prefabs() {
    // `BroBase.meleeType`: McBrover punches, Brononymous and Nebro knife, and
    // Indiana swings his pickaxe (gun row 0, columns 17..=23).
    let cells = |id: usize| -> std::collections::BTreeSet<_> {
        ladder_trace(id, press_melee())
            .into_iter()
            .map(|(_, body, gun)| {
                let cell = |rect: Rect| {
                    (
                        (rect.min.x / BODY_SIZE) as usize,
                        (rect.min.y / BODY_SIZE) as usize,
                    )
                };
                (cell(body.unwrap()), gun.map(cell))
            })
            .collect()
    };
    assert!(cells(5).iter().any(|&(body, _)| body == (28, 8)));
    for id in [8, 14] {
        assert!(cells(id).iter().any(|&(body, _)| body == (20, 5)), "{id}");
    }
    assert!(cells(12).iter().any(|&(_, gun)| gun == Some((20, 0))));
}

#[test]
fn grenade_thrown_in_a_ladder_shaft_falls_instead_of_sticking_in_the_wall() {
    // `Grenade.Launch` pushes a grenade that starts inside a wall back out.
    for facing in [1.0, -1.0] {
        let mut app = ladder_app(0);
        let pos = player_state(&mut app).0;
        let col = (pos.x / TILE).round() as usize;
        for row in &mut app.world_mut().resource_mut::<TerrainGrid>().cells[1..=6] {
            row[col - 1] = 1;
            row[col + 1] = 1;
        }
        let world = app.world_mut();
        world
            .query::<&mut Player>()
            .single_mut(world)
            .unwrap()
            .facing = facing;
        step_app(&mut app, press_special());
        let mut lowest = f32::MAX;
        for _ in 0..75 {
            step_app(&mut app, PlayerInput::default());
            let world = app.world_mut();
            for tf in world
                .query_filtered::<&Transform, With<Grenade>>()
                .iter(world)
            {
                lowest = lowest.min(tf.translation.y);
            }
        }
        assert!(
            lowest < pos.y - 8.0,
            "facing {facing}: hero at {}, grenade at {lowest}",
            pos.y
        );
    }
}

#[test]
fn grenades_can_be_thrown_back_from_a_ladder() {
    let mut app = ladder_app(0);
    let pos = player_state(&mut app).0;
    let grenade = app
        .world_mut()
        .spawn((
            Grenade {
                vel: Vec2::new(-10.0, 0.0),
                life: 0.25,
                spin: 0.0,
                def: bro_defs::by_id(0).unwrap().special,
                stuck: false,
            },
            RambroFragGrenade::default(),
            Sprite::default(),
            Transform::from_xyz(pos.x + 6.0, pos.y + 6.0, Z_BULLET - 0.2),
        ))
        .id();
    step_app(&mut app, press_melee());
    let vel = app.world().get::<Grenade>(grenade).unwrap().vel;
    assert!(vel.x >= 180.0, "grenade must fly forward, vel={vel:?}");
    assert!(!buffs(&app).rambro_knife_active);
}

#[test]
fn hero_stays_put_while_his_special_is_remote_controlled() {
    // `CheckInput` hands directions and jump to the rocket, reticle, or RC car.
    for (id, active) in [
        (
            7,
            (|b| b.remote_rocket_active) as fn(&ActiveSpecialBuffs) -> bool,
        ),
        (11, |b| b.brobocop_targeting_active),
        (37, |b| b.burt_brommer.aiming),
        (43, |b| b.bronnar_jensen.car.is_some()),
    ] {
        let mut app = bro_app(id);
        run_for(&mut app, 0.2, PlayerInput::default());
        let special = PlayerInput {
            special_just_pressed: true,
            ..default()
        };
        step_app(&mut app, special);
        for _ in 0..60 {
            if active(app.world().resource::<ActiveSpecialBuffs>()) {
                break;
            }
            step_app(&mut app, PlayerInput::default());
        }
        let start = player_state(&mut app).0;
        // A ladder in reach: Up must not climb it either.
        let hero_col = (start.x / TILE).round() as usize;
        for row in &mut app.world_mut().resource_mut::<TerrainGrid>().cells[1..=5] {
            row[hero_col] = 6;
        }
        for (dir, jump) in [
            (hold(true, false, false, false), true),
            (hold(false, true, false, false), false),
            (hold(false, false, true, false), true),
            (hold(false, false, false, true), false),
        ] {
            let steer = PlayerInput {
                jump_just_pressed: jump,
                jump_button_just_pressed: jump,
                jump_held: jump,
                ..dir
            };
            run_for(&mut app, 0.1, steer);
            assert!(
                active(app.world().resource::<ActiveSpecialBuffs>()),
                "bro {id} must still be steering"
            );
            let (player, pos) = player_full(&mut app);
            assert!(
                pos.distance(start) < 0.5 && player.grounded,
                "bro {id} moved from {start} to {pos} with {steer:?}"
            );
            assert!(
                !player.on_ladder && !player.ducking,
                "bro {id} reacted to {steer:?}"
            );
        }
    }
}

#[test]
fn dredd_can_jump_but_not_walk_right_after_his_rocket() {
    let mut app = bro_app(7);
    run_for(&mut app, 0.2, PlayerInput::default());
    let start = player_state(&mut app).0;
    app.world_mut()
        .resource_mut::<ActiveSpecialBuffs>()
        .remote_rocket_delay = 0.25;
    run_for(&mut app, 0.05, hold(true, false, false, true));
    let (player, pos) = player_full(&mut app);
    assert!(player.grounded && pos.distance(start) < 0.5, "{pos}");
    let jump = PlayerInput {
        jump_just_pressed: true,
        jump_button_just_pressed: true,
        jump_held: true,
        ..default()
    };
    run_for(&mut app, 0.05, jump);
    assert!(!player_full(&mut app).0.grounded, "Jump is free again");
}

#[test]
fn held_up_does_not_stretch_a_jump_right_after_the_rocket() {
    // Up also sets `jump_held`, which would keep the jump boost going.
    let rise = |held: PlayerInput| {
        let mut app = bro_app(7);
        run_for(&mut app, 0.2, PlayerInput::default());
        let jump = PlayerInput {
            jump_just_pressed: true,
            jump_button_just_pressed: true,
            jump_held: true,
            ..default()
        };
        step_app(&mut app, jump);
        app.world_mut()
            .resource_mut::<ActiveSpecialBuffs>()
            .remote_rocket_delay = 0.25;
        run_for(&mut app, 0.15, held);
        player_state(&mut app).0.y
    };
    let up = PlayerInput {
        jump_held: true,
        ..hold(true, false, false, false)
    };
    let button = PlayerInput {
        jump_held: true,
        ..default()
    };
    let free = rise(PlayerInput::default());
    assert_eq!(rise(up), free);
    assert!(rise(button) > free + 1.0, "the button still works");
}

#[test]
fn brocketeer_recoils_from_punching_a_propane_tank() {
    let mut app = bro_app(27);
    app.insert_resource(crate::doodads::DoodadSprites::default());
    run_for(&mut app, 0.05, PlayerInput::default());
    let start = player_state(&mut app).0;
    let col = (start.x / TILE).round() as usize + 1;
    app.world_mut().resource_mut::<TerrainGrid>().cells[1][col] = 17;
    let punch = PlayerInput {
        melee_just_pressed: true,
        ..default()
    };
    step_app(&mut app, punch);
    let mut recoiled = false;
    for _ in 0..30 {
        step_app(&mut app, PlayerInput::default());
        recoiled |= player_full(&mut app).0.vel.x < -10.0;
    }
    let grid = app.world().resource::<TerrainGrid>();
    assert!(grid.lit_barrels.contains_key(&(col, 1)));
    assert!(recoiled);
}
