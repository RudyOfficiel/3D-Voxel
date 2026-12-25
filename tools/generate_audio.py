#!/usr/bin/env python3
"""Génère les sons et musiques originaux d'Astralith (synthèse procédurale).

Aucun échantillon extérieur n'est utilisé : tous les fichiers WAV de `assets/sounds` et
`assets/music` sont calculés ici, de façon déterministe (même résultat à chaque exécution).
Ce sont des ressources originales du projet, libres d'utilisation avec le jeu, et
remplaçables plus tard par des enregistrements ou compositions définitifs.

Format : WAV mono 16 bits, 22 050 Hz (compact et décodable par rodio).

Usage : python3 tools/generate_audio.py
"""

import math
import os
import random
import struct
import wave

RATE = 22050
ROOT = os.path.normpath(os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "assets"))
SOUNDS_DIR = os.path.join(ROOT, "sounds")
MUSIC_DIR = os.path.join(ROOT, "music")


# ---------------------------------------------------------------------------
# Primitives de synthèse
# ---------------------------------------------------------------------------

def seconds(duration):
    return int(round(RATE * duration))


def silence(duration):
    return [0.0] * seconds(duration)


def noise(n, seed):
    rng = random.Random(seed)
    return [rng.uniform(-1.0, 1.0) for _ in range(n)]


def lowpass(samples, cutoff_hz):
    a = 1.0 - math.exp(-2.0 * math.pi * cutoff_hz / RATE)
    y = 0.0
    out = []
    for x in samples:
        y += a * (x - y)
        out.append(y)
    return out


def highpass(samples, cutoff_hz):
    low = lowpass(samples, cutoff_hz)
    return [x - l for x, l in zip(samples, low)]


def sine(freq, duration, amp=1.0, phase=0.0):
    """Onde sinusoïdale ; `freq` peut être un nombre ou une fonction du temps (Hz)."""
    n = seconds(duration)
    out = [0.0] * n
    ph = phase
    for i in range(n):
        t = i / RATE
        f = freq(t) if callable(freq) else freq
        ph += 2.0 * math.pi * f / RATE
        out[i] = amp * math.sin(ph)
    return out


def pluck(freq, duration, amp=1.0, decay=0.18, harmonics=(1.0, 0.35, 0.12)):
    """Note pincée : fondamentale et harmoniques qui s'éteignent exponentiellement."""
    n = seconds(duration)
    out = [0.0] * n
    for i in range(n):
        t = i / RATE
        env = math.exp(-t / decay) * min(1.0, t / 0.004)
        value = 0.0
        for k, weight in enumerate(harmonics, start=1):
            value += weight * math.sin(2.0 * math.pi * freq * k * t)
        out[i] = amp * env * value
    return out


def attack_decay(samples, attack_s=0.005, decay_s=0.12):
    """Applique une attaque linéaire puis une décroissance exponentielle."""
    n = len(samples)
    out = list(samples)
    for i in range(n):
        t = i / RATE
        if t < attack_s:
            env = t / attack_s if attack_s > 0 else 1.0
        else:
            env = math.exp(-(t - attack_s) / max(decay_s, 1e-4))
        out[i] *= env
    return out


def fade_edges(samples, ms=4.0):
    n = min(seconds(ms / 1000.0), len(samples) // 2)
    for i in range(n):
        g = i / n
        samples[i] *= g
        samples[-1 - i] *= g
    return samples


def mix_into(target, source, start_s, gain=1.0):
    start = max(0, seconds(start_s))
    end = min(len(target), start + len(source))
    for i in range(start, end):
        target[i] += source[i - start] * gain
    return target


def pad(freqs, duration, amp=0.3, attack=1.2, release=1.0, detune=0.15):
    """Nappe douce : sinusoïdes légèrement désaccordées avec attaque et relâchement."""
    n = seconds(duration)
    out = [0.0] * n
    for f in freqs:
        for offset, strength in ((-detune, 0.5), (0.0, 0.7), (detune, 0.5)):
            ff = f + offset
            w = 2.0 * math.pi * ff / RATE
            ph = (f * 0.37 + offset) % (2.0 * math.pi)
            for i in range(n):
                out[i] += strength * amp * math.sin(w * i + ph)
    for i in range(n):
        t = i / RATE
        env_in = min(1.0, t / attack) if attack > 0 else 1.0
        env_out = min(1.0, (duration - t) / release) if release > 0 else 1.0
        out[i] *= env_in * max(0.0, env_out)
    return out


def echo(samples, delay_s, feedback=0.35, mix=0.5):
    """Écho simple (réflexion retardée atténuée)."""
    d = seconds(delay_s)
    out = list(samples)
    for i in range(d, len(samples)):
        out[i] += out[i - d] * feedback * mix
    return out


def seamless_loop(samples, xfade_s=0.8):
    """Rend une boucle sans claquement : la fin est fondue dans le début."""
    n = seconds(xfade_s)
    body = len(samples) - n
    if body <= 0:
        return samples
    out = list(samples[:body])
    for i in range(n):
        g = i / n
        out[i] = samples[i] * g + samples[body + i] * (1.0 - g)
    return out


def write_wav(path, samples, peak=0.85, seamless=False, xfade_s=0.8):
    if seamless:
        samples = seamless_loop(samples, xfade_s)
    else:
        samples = fade_edges(list(samples), 4.0)
    maximum = max((abs(x) for x in samples), default=0.0)
    scale = (peak / maximum) if maximum > 1e-9 else 0.0
    pcm = [max(-32767, min(32767, int(round(s * scale * 32767.0)))) for s in samples]
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with wave.open(path, "wb") as wav:
        wav.setnchannels(1)
        wav.setsampwidth(2)
        wav.setframerate(RATE)
        wav.writeframes(struct.pack("<%dh" % len(pcm), *pcm))
    duration = len(pcm) / RATE
    print(f"{os.path.relpath(path, ROOT):32s} {duration:6.2f} s  {os.path.getsize(path) / 1024:7.1f} Kio")


# ---------------------------------------------------------------------------
# Effets sonores (assets/sounds)
# ---------------------------------------------------------------------------

def sfx_steps():
    n = seconds(0.14)
    grass = attack_decay(lowpass(noise(n, 11), 1800.0), 0.004, 0.045)
    write_wav(os.path.join(SOUNDS_DIR, "step_grass.wav"), grass, 0.5)

    n = seconds(0.14)
    dirt = attack_decay(lowpass(noise(n, 12), 900.0), 0.003, 0.04)
    mix_into(dirt, attack_decay(sine(85.0, 0.1, 0.8), 0.002, 0.03), 0.0, 0.7)
    write_wav(os.path.join(SOUNDS_DIR, "step_dirt.wav"), dirt, 0.55)

    n = seconds(0.17)
    sand = attack_decay(highpass(noise(n, 13), 1200.0), 0.012, 0.06)
    write_wav(os.path.join(SOUNDS_DIR, "step_sand.wav"), sand, 0.45)

    n = seconds(0.11)
    stone = attack_decay(highpass(noise(n, 14), 1500.0), 0.001, 0.015)
    mix_into(stone, attack_decay(sine(110.0, 0.09, 0.9), 0.001, 0.03), 0.0, 0.8)
    write_wav(os.path.join(SOUNDS_DIR, "step_stone.wav"), stone, 0.55)

    n = seconds(0.13)
    wood = attack_decay(lowpass(noise(n, 15), 700.0), 0.002, 0.03)
    mix_into(wood, attack_decay(pluck(210.0, 0.12, 0.9, 0.035, (1.0, 0.4)), 0.001, 0.05), 0.0, 0.8)
    write_wav(os.path.join(SOUNDS_DIR, "step_wood.wav"), wood, 0.55)

    n = seconds(0.18)
    leaves = highpass(noise(n, 16), 1800.0)
    rng = random.Random(17)
    for i in range(len(leaves)):
        leaves[i] *= 0.55 + 0.45 * math.sin(i * 0.07 + rng.uniform(0.0, 0.2))
    leaves = attack_decay(leaves, 0.006, 0.07)
    write_wav(os.path.join(SOUNDS_DIR, "step_leaves.wav"), leaves, 0.45)


def sfx_player():
    # Saut : petit souffle montant.
    jump = sine(lambda t: 190.0 + 170.0 * (t / 0.18), 0.18, 0.5)
    jump = lowpass(jump, 1400.0)
    mix_into(jump, attack_decay(highpass(noise(seconds(0.16), 21), 900.0), 0.01, 0.05), 0.0, 0.35)
    write_wav(os.path.join(SOUNDS_DIR, "jump.wav"), attack_decay(jump, 0.01, 0.13), 0.5)

    # Atterrissage : thump grave + bruit sourd.
    land = attack_decay(sine(lambda t: 95.0 - 40.0 * (t / 0.2), 0.2, 1.0), 0.003, 0.06)
    mix_into(land, attack_decay(lowpass(noise(seconds(0.2), 22), 600.0), 0.002, 0.05), 0.0, 0.7)
    write_wav(os.path.join(SOUNDS_DIR, "land.wav"), land, 0.65)

    # Coup de pioche / de main pendant le minage.
    tick = attack_decay(noise(seconds(0.08), 23), 0.001, 0.02)
    mix_into(tick, attack_decay(pluck(720.0, 0.07, 0.8, 0.02, (1.0, 0.5)), 0.001, 0.03), 0.0, 0.7)
    write_wav(os.path.join(SOUNDS_DIR, "mine_tick.wav"), tick, 0.55)

    # Récolte : matières souples, bois, pierre.
    soft = attack_decay(lowpass(noise(seconds(0.24), 24), 1100.0), 0.004, 0.09)
    mix_into(soft, attack_decay(noise(seconds(0.16), 25), 0.02, 0.06), 0.05, 0.5)
    write_wav(os.path.join(SOUNDS_DIR, "break_soft.wav"), soft, 0.6)

    wood = attack_decay(lowpass(noise(seconds(0.24), 26), 900.0), 0.002, 0.07)
    mix_into(wood, attack_decay(pluck(180.0, 0.22, 0.9, 0.06, (1.0, 0.5, 0.2)), 0.002, 0.08), 0.0, 0.9)
    write_wav(os.path.join(SOUNDS_DIR, "break_wood.wav"), wood, 0.65)

    stone = attack_decay(highpass(noise(seconds(0.28), 27), 700.0), 0.002, 0.06)
    mix_into(stone, attack_decay(sine(120.0, 0.2, 0.9), 0.001, 0.05), 0.0, 0.8)
    mix_into(stone, attack_decay(noise(seconds(0.1), 28), 0.002, 0.03), 0.1, 0.4)
    write_wav(os.path.join(SOUNDS_DIR, "break_stone.wav"), stone, 0.65)

    # Pose de bloc.
    soft = attack_decay(lowpass(noise(seconds(0.15), 31), 800.0), 0.004, 0.04)
    mix_into(soft, attack_decay(sine(90.0, 0.12, 0.8), 0.002, 0.035), 0.0, 0.7)
    write_wav(os.path.join(SOUNDS_DIR, "place_soft.wav"), soft, 0.55)

    wood = attack_decay(lowpass(noise(seconds(0.15), 32), 600.0), 0.002, 0.03)
    mix_into(wood, attack_decay(pluck(190.0, 0.14, 0.9, 0.045, (1.0, 0.4)), 0.001, 0.05), 0.0, 0.9)
    write_wav(os.path.join(SOUNDS_DIR, "place_wood.wav"), wood, 0.55)

    stone = attack_decay(noise(seconds(0.14), 33), 0.001, 0.018)
    mix_into(stone, attack_decay(pluck(420.0, 0.12, 0.7, 0.025, (1.0, 0.3)), 0.001, 0.03), 0.0, 0.7)
    write_wav(os.path.join(SOUNDS_DIR, "place_stone.wav"), stone, 0.55)

    # Manger : trois petits croquements.
    eat = silence(0.34)
    for index, start in enumerate((0.0, 0.11, 0.22)):
        crunch = attack_decay(highpass(noise(seconds(0.09), 40 + index), 500.0), 0.004, 0.025)
        mix_into(eat, crunch, start, 0.8 - index * 0.12)
    write_wav(os.path.join(SOUNDS_DIR, "eat.wav"), eat, 0.55)

    # Dégâts subis.
    hurt = sine(lambda t: 240.0 - 130.0 * (t / 0.28), 0.28, 0.8)
    hurt = attack_decay(hurt, 0.004, 0.1)
    mix_into(hurt, attack_decay(lowpass(noise(seconds(0.2), 44), 700.0), 0.002, 0.05), 0.0, 0.8)
    write_wav(os.path.join(SOUNDS_DIR, "hurt.wav"), hurt, 0.6)

    # Ramassage : deux notes montantes.
    pickup = silence(0.2)
    mix_into(pickup, pluck(523.25, 0.09, 0.8, 0.035, (1.0, 0.3)), 0.0, 0.8)
    mix_into(pickup, pluck(783.99, 0.11, 0.8, 0.045, (1.0, 0.3)), 0.075, 0.8)
    write_wav(os.path.join(SOUNDS_DIR, "pickup.wav"), pickup, 0.5)

    # Fabrication : trois taps boisés montants + petite brillance.
    craft = silence(0.4)
    for index, (freq, start) in enumerate(((196.0, 0.0), (246.94, 0.09), (293.66, 0.18))):
        mix_into(craft, attack_decay(pluck(freq, 0.14, 0.9, 0.05, (1.0, 0.45)), 0.001, 0.07), start, 0.8)
    mix_into(craft, pluck(1174.66, 0.18, 0.3, 0.06, (1.0, 0.2)), 0.22, 0.5)
    write_wav(os.path.join(SOUNDS_DIR, "craft.wav"), craft, 0.55)

    # Interaction douce (clic boisé).
    interact = attack_decay(pluck(330.0, 0.13, 0.9, 0.035, (1.0, 0.35)), 0.002, 0.05)
    write_wav(os.path.join(SOUNDS_DIR, "interact.wav"), interact, 0.45)

    # Nourrir un Sylvain : bruissement + petit carillon.
    feed = silence(0.3)
    mix_into(feed, attack_decay(highpass(noise(seconds(0.16), 51), 1400.0), 0.01, 0.05), 0.0, 0.4)
    mix_into(feed, pluck(659.25, 0.2, 0.7, 0.08, (1.0, 0.25)), 0.08, 0.7)
    write_wav(os.path.join(SOUNDS_DIR, "feed.wav"), feed, 0.45)

    # Tonte : souffle soyeux + note douce.
    wool = silence(0.38)
    mix_into(wool, attack_decay(highpass(noise(seconds(0.28), 52), 900.0), 0.02, 0.09), 0.0, 0.5)
    mix_into(wool, pluck(587.33, 0.2, 0.6, 0.08, (1.0, 0.2)), 0.14, 0.7)
    write_wav(os.path.join(SOUNDS_DIR, "harvest_wool.wav"), wool, 0.45)

    # Naissance d'un petit Sylvain : carillon chaleureux en tierce majeure.
    breed = silence(0.55)
    mix_into(breed, pluck(440.0, 0.3, 0.7, 0.11, (1.0, 0.25)), 0.0, 0.7)
    mix_into(breed, pluck(554.37, 0.3, 0.7, 0.12, (1.0, 0.25)), 0.12, 0.7)
    mix_into(breed, pluck(659.25, 0.35, 0.6, 0.14, (1.0, 0.2)), 0.24, 0.6)
    write_wav(os.path.join(SOUNDS_DIR, "breed.wav"), breed, 0.5)


def sfx_creatures():
    # Sylvain : bêlement doux avec vibrato.
    def bleat(t):
        vibrato = 1.0 + 0.035 * math.sin(2.0 * math.pi * 7.0 * t)
        base = 360.0 + 40.0 * math.sin(math.pi * min(1.0, t / 0.42))
        return base * vibrato

    call = sine(bleat, 0.44, 0.6)
    call = lowpass(call, 1600.0)
    mix_into(call, attack_decay(lowpass(noise(seconds(0.3), 61), 900.0), 0.03, 0.15), 0.05, 0.12)
    write_wav(os.path.join(SOUNDS_DIR, "sylvain_call.wav"), attack_decay(call, 0.03, 0.3), 0.45)

    # Sylvain touché : bêlement plus aigu et bref.
    def startled(t):
        return (470.0 + 60.0 * t / 0.22) * (1.0 + 0.05 * math.sin(2.0 * math.pi * 11.0 * t))

    hit = attack_decay(lowpass(sine(startled, 0.22, 0.7), 1900.0), 0.01, 0.09)
    write_wav(os.path.join(SOUNDS_DIR, "sylvain_hit.wav"), hit, 0.5)

    # Roncier : grondement grave et rauque.
    growl = sine(lambda t: 82.0 + 14.0 * math.sin(2.0 * math.pi * 3.2 * t), 0.55, 0.8)
    rough = lowpass(noise(seconds(0.55), 62), 420.0)
    for i in range(len(growl)):
        t = i / RATE
        growl[i] *= 0.65 + 0.35 * math.sin(2.0 * math.pi * 17.0 * t)
        growl[i] += rough[i] * 0.55 * (0.6 + 0.4 * math.sin(2.0 * math.pi * 9.0 * t))
    growl = attack_decay(growl, 0.04, 0.32)
    write_wav(os.path.join(SOUNDS_DIR, "roncier_growl.wav"), growl, 0.6)

    # Roncier touché : grognement bref + impact.
    hit = silence(0.24)
    mix_into(hit, attack_decay(sine(lambda t: 150.0 - 40.0 * t / 0.2, 0.2, 0.8), 0.005, 0.08), 0.0, 0.7)
    mix_into(hit, attack_decay(lowpass(noise(seconds(0.16), 63), 650.0), 0.002, 0.04), 0.0, 0.6)
    write_wav(os.path.join(SOUNDS_DIR, "roncier_hit.wav"), hit, 0.55)


# ---------------------------------------------------------------------------
# Ambiances (assets/sounds) et musiques (assets/music), boucles sans claquement
# ---------------------------------------------------------------------------

def ambience_day():
    total = 20.8
    n = seconds(total)
    track = [0.0] * n

    # Vent doux dans les feuilles : bruit filtré, lentement modulé.
    wind = lowpass(noise(n, 71), 420.0)
    for i in range(n):
        t = i / RATE
        lfo = 0.55 + 0.25 * math.sin(2.0 * math.pi * 0.06 * t) + 0.2 * math.sin(2.0 * math.pi * 0.13 * t + 1.1)
        track[i] += wind[i] * lfo * 0.55

    # Bruissement des feuilles : bruit plus aigu, modulé par rafales.
    rustle = highpass(lowpass(noise(n, 72), 2600.0), 700.0)
    for i in range(n):
        t = i / RATE
        gust = max(0.0, math.sin(2.0 * math.pi * 0.09 * t + 0.4)) ** 2
        track[i] += rustle[i] * gust * 0.22

    # Chants d'oiseaux discrets, répartis dans la boucle.
    rng = random.Random(73)
    bird_times = [1.2, 1.7, 2.4, 5.1, 8.6, 9.2, 9.7, 12.8, 15.3, 15.9, 18.2]
    for index, start in enumerate(bird_times):
        base = rng.uniform(2500.0, 3300.0)
        length = rng.uniform(0.09, 0.18)
        sweep = rng.uniform(-500.0, 700.0)

        def chirp(t, base=base, length=length, sweep=sweep):
            return base + sweep * (t / length)

        bird = sine(chirp, length, 0.5)
        bird = attack_decay(bird, 0.012, length * 0.6)
        mix_into(track, bird, start, rng.uniform(0.16, 0.28))
        if index % 3 == 0:
            second = attack_decay(sine(lambda t, b=base, s=sweep, l=length: b + 250.0 + s * (t / l), length * 0.8, 0.4), 0.01, length * 0.5)
            mix_into(track, second, start + length + 0.04, 0.2)

    write_wav(os.path.join(SOUNDS_DIR, "ambient_day.wav"), track, 0.5, seamless=True, xfade_s=0.8)


def ambience_night():
    total = 20.8
    n = seconds(total)
    track = [0.0] * n

    # Vent nocturne plus grave.
    wind = lowpass(noise(n, 81), 280.0)
    for i in range(n):
        t = i / RATE
        lfo = 0.6 + 0.3 * math.sin(2.0 * math.pi * 0.05 * t + 0.7)
        track[i] += wind[i] * lfo * 0.6

    # Grillons : petites impulsions aiguës en groupes réguliers.
    rng = random.Random(82)
    step = 1.15
    start = 0.25
    while start < total - 0.5:
        freq = rng.uniform(4100.0, 4500.0)
        for pulse in range(3):
            length = 0.035
            cricket = sine(freq, length, 0.5)
            cricket = attack_decay(cricket, 0.005, 0.02)
            mix_into(track, cricket, start + pulse * 0.055, rng.uniform(0.08, 0.14))
        start += step + rng.uniform(-0.12, 0.16)

    # Deux hululements lointains.
    for hoot_start in (6.0, 14.6):
        for offset, length, freq in ((0.0, 0.32, 320.0), (0.42, 0.42, 292.0)):
            hoot = sine(lambda t, f=freq: f - 14.0 * (t / 0.4), length, 0.5)
            hoot = lowpass(attack_decay(hoot, 0.06, length * 0.8), 900.0)
            mix_into(track, hoot, hoot_start + offset, 0.16)

    write_wav(os.path.join(SOUNDS_DIR, "ambient_night.wav"), track, 0.45, seamless=True, xfade_s=0.8)


def music_day():
    total = 25.0
    n = seconds(total)
    track = [0.0] * n

    # Progression douce en ré majeur : D, Bm, G, Asus4.
    chords = [
        (146.83, 220.00, 369.99),
        (123.47, 185.00, 293.66),
        (98.00, 146.83, 246.94),
        (110.00, 164.81, 293.66),
    ]
    chord_len = total / len(chords)
    for index, freqs in enumerate(chords):
        layer = pad(freqs, chord_len + 0.6, amp=0.16, attack=1.4, release=1.6, detune=0.12)
        mix_into(track, layer, index * chord_len, 1.0)

    # Mélodie claire et espacée (gamme pentatonique de ré majeur).
    melody = [
        (1.0, 587.33, 0.9),
        (2.6, 739.99, 0.75),
        (4.2, 880.00, 0.85),
        (5.8, 739.99, 0.65),
        (7.4, 659.25, 0.8),
        (9.0, 587.33, 0.7),
        (10.9, 493.88, 0.8),
        (12.6, 587.33, 0.75),
        (14.4, 659.25, 0.7),
        (16.0, 739.99, 0.85),
        (17.8, 880.00, 0.75),
        (19.4, 987.77, 0.7),
        (21.2, 739.99, 0.65),
        (22.8, 587.33, 0.7),
    ]
    for start, freq, amp in melody:
        note = pluck(freq, 1.6, 0.55, 0.42, (1.0, 0.28, 0.08))
        mix_into(track, note, start, amp * 0.42)
        mix_into(track, note, start + 0.31, amp * 0.16)
        mix_into(track, note, start + 0.62, amp * 0.07)

    # Souffle très léger pour lier le tout.
    air = lowpass(noise(n, 91), 500.0)
    for i in range(n):
        track[i] += air[i] * 0.06

    write_wav(os.path.join(MUSIC_DIR, "music_day.wav"), track, 0.6, seamless=True, xfade_s=1.0)


def music_night():
    total = 25.0
    n = seconds(total)
    track = [0.0] * n

    # Nappe grave et lente en ré mineur.
    drone = pad((73.42, 110.0), total, amp=0.2, attack=2.5, release=2.5, detune=0.08)
    for i in range(n):
        t = i / RATE
        breath = 0.72 + 0.28 * math.sin(2.0 * math.pi * 0.05 * t + 0.3)
        track[i] += drone[i] * breath

    pads = [
        (0.0, (146.83, 174.61, 220.00)),
        (8.0, (130.81, 164.81, 196.00)),
        (16.0, (146.83, 174.61, 220.00)),
    ]
    for start, freqs in pads:
        layer = pad(freqs, 9.0, amp=0.1, attack=2.2, release=2.4, detune=0.1)
        mix_into(track, layer, start, 0.9)

    # Cloches de verre espacées (gamme mineure).
    bells = [
        (2.4, 587.33, 0.5),
        (5.6, 698.46, 0.42),
        (9.2, 783.99, 0.48),
        (12.6, 880.00, 0.4),
        (15.8, 783.99, 0.44),
        (19.0, 587.33, 0.46),
        (22.2, 523.25, 0.4),
    ]
    for start, freq, amp in bells:
        bell = pluck(freq, 2.4, 0.5, 0.75, (1.0, 0.18, 0.06))
        mix_into(track, bell, start, amp * 0.5)
        mix_into(track, bell, start + 0.42, amp * 0.18)

    # Vent froid très discret.
    air = lowpass(noise(n, 92), 320.0)
    for i in range(n):
        track[i] += air[i] * 0.1

    write_wav(os.path.join(MUSIC_DIR, "music_night.wav"), track, 0.55, seamless=True, xfade_s=1.0)


def main():
    os.makedirs(SOUNDS_DIR, exist_ok=True)
    os.makedirs(MUSIC_DIR, exist_ok=True)
    sfx_steps()
    sfx_player()
    sfx_creatures()
    ambience_day()
    ambience_night()
    music_day()
    music_night()


if __name__ == "__main__":
    main()
