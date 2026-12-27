/** Fait entendre la table de mixage : même ordre et mêmes réglages que `bus_filters` dans `graph.rs`. */
import { laneOf } from "../../domain/timeline";
import type { Bus, Content, Lane } from "../../domain/types";

export const busId = (track: Bus, index: number) => `${track}:${index}`;

/** Seuil, rapport : comme `console::compressor`. Le navigateur ajoute lui-même le volume rendu. */
const squeeze = (amount: number) => ({ threshold: -10 - 22 * amount, ratio: 1.5 + 4.5 * amount });

interface Strip {
  input: GainNode;
  cut: BiquadFilterNode;
  bands: BiquadFilterNode[];
  compressor: DynamicsCompressorNode;
  pan: StereoPannerNode;
  volume: GainNode;
  meter: AnalyserNode;
  /** Branchements actuels : ils ne changent que si un module entre ou sort. */
  route: string;
}

export interface Sound {
  gain: (value: number) => void;
  close: () => void;
}

const SILENCE = -60;

export class Mixer {
  private context: AudioContext | null = null;
  private master: GainNode | null = null;
  private meters: AnalyserNode[] = [];
  private strips = new Map<string, Strip>();
  private sources = new WeakMap<HTMLMediaElement, MediaElementAudioSourceNode>();
  private samples = new Float32Array(1024);
  private content: Pick<Content, "lanes" | "masterVolume"> = { lanes: [], masterVolume: 1 };
  /** Voies écoutées seules. Jamais enregistré ni exporté. */
  solo: ReadonlySet<string> = new Set();

  private open(): AudioContext | null {
    if (this.context) return this.context;
    try {
      const context = new AudioContext({ latencyHint: "interactive" });
      const master = context.createGain();
      const sides = context.createChannelSplitter(2);
      this.meters = [0, 1].map((side) => {
        const meter = context.createAnalyser();
        meter.fftSize = 1024;
        sides.connect(meter, side);
        return meter;
      });
      master.connect(sides);
      master.connect(context.destination);
      this.context = context;
      this.master = master;
    } catch {
      // Sans carte son, la lecture continue en silence.
      return null;
    }
    return this.context;
  }

  /** À appeler pendant un clic ou une touche : le navigateur l'exige. */
  resume() {
    if (this.context?.state === "suspended") void this.context.resume();
  }

  private strip(id: string): Strip | null {
    const known = this.strips.get(id);
    if (known) return known;
    const context = this.open();
    if (!context || !this.master) return null;
    const filter = (type: BiquadFilterType) => {
      const node = context.createBiquadFilter();
      node.type = type;
      return node;
    };
    const input = context.createGain();
    // Une voix en mono occupe les deux côtés, comme à l'export.
    input.channelCount = 2;
    input.channelCountMode = "explicit";
    const strip: Strip = {
      input,
      cut: filter("highpass"),
      bands: [filter("lowshelf"), filter("peaking"), filter("peaking"), filter("highshelf")],
      compressor: context.createDynamicsCompressor(),
      pan: context.createStereoPanner(),
      volume: context.createGain(),
      meter: context.createAnalyser(),
      route: "",
    };
    // -3 dB à la fréquence de coupure.
    strip.cut.Q.value = 20 * Math.log10(Math.SQRT1_2);
    strip.bands[1].Q.value = strip.bands[2].Q.value = 1;
    strip.compressor.knee.value = 0;
    strip.compressor.attack.value = 0.005;
    strip.compressor.release.value = 0.15;
    strip.meter.fftSize = 1024;
    strip.pan.connect(strip.volume);
    strip.volume.connect(strip.meter);
    strip.volume.connect(this.master);
    this.strips.set(id, strip);
    this.adjust(id, strip);
    return strip;
  }

  configure(content: Pick<Content, "lanes" | "masterVolume">, solo = this.solo) {
    this.content = content;
    this.solo = solo;
    this.strips.forEach((strip, id) => this.adjust(id, strip));
    if (this.master) this.slide(this.master.gain, content.masterVolume);
  }

  /** Sans saut, qui s'entendrait comme un clic. */
  private slide(param: AudioParam, value: number) {
    param.setTargetAtTime(value, this.context!.currentTime, 0.015);
  }

  private adjust(id: string, strip: Strip) {
    const [track, index] = id.split(":");
    const lane = laneOf(this.content.lanes, track as Bus, Number(index));
    const compression = lane.compression / 100;
    const route = `${lane.lowCut > 0}:${compression > 0}`;
    if (route !== strip.route) {
      const { input, cut, bands, compressor, pan } = strip;
      for (const node of [input, cut, ...bands, compressor]) node.disconnect();
      const chain: AudioNode[] = [input, ...(lane.lowCut > 0 ? [cut] : []), ...bands, ...(compression > 0 ? [compressor] : []), pan];
      chain.slice(1).forEach((node, i) => chain[i].connect(node));
      strip.route = route;
    }
    if (lane.lowCut > 0) strip.cut.frequency.value = lane.lowCut;
    this.shape(strip.bands, lane);
    const { threshold, ratio } = squeeze(compression);
    strip.compressor.threshold.value = threshold;
    strip.compressor.ratio.value = ratio;
    this.slide(strip.pan.pan, lane.pan / 100);
    this.slide(strip.volume.gain, lane.muted || (this.solo.size > 0 && !this.solo.has(id)) ? 0 : lane.volume);
  }

  private shape(bands: BiquadFilterNode[], lane: Lane) {
    bands.forEach((band, i) => {
      band.frequency.value = lane.eq[i].freq;
      band.gain.value = lane.eq[i].gain;
    });
  }

  /** Relie un lecteur à sa voie. Son volume passe ensuite par ici, même au-delà de 100 %. */
  connect(element: HTMLMediaElement, id: string): Sound {
    const strip = this.strip(id);
    if (!strip || !this.context) {
      return { gain: (value) => void (element.volume = Math.min(1, Math.max(0, value))), close: () => {} };
    }
    const source = this.sources.get(element) ?? this.context.createMediaElementSource(element);
    this.sources.set(element, source);
    const fader = this.context.createGain();
    fader.gain.value = 0;
    source.connect(fader).connect(strip.input);
    return {
      gain: (value) => {
        fader.gain.value = value;
      },
      close: () => {
        source.disconnect();
        fader.disconnect();
      },
    };
  }

  private peak(meter: AnalyserNode | undefined): number {
    if (!meter || this.context?.state !== "running") return SILENCE;
    meter.getFloatTimeDomainData(this.samples);
    let most = 0;
    for (const value of this.samples) most = Math.max(most, Math.abs(value));
    return most > 0 ? Math.max(SILENCE, 20 * Math.log10(most)) : SILENCE;
  }

  /** Crête du moment, en dB. */
  level = (id: string) => this.peak(this.strips.get(id)?.meter);
  masterLevels = () => [this.peak(this.meters[0]), this.peak(this.meters[1])];

  /** Courbe de l'égaliseur, en dB, pour ces fréquences. */
  curve(lane: Lane, frequencies: Float32Array<ArrayBuffer>): number[] {
    const context = this.open();
    const sum = Array.from(frequencies, () => 0);
    if (!context) return sum;
    const types: BiquadFilterType[] = ["lowshelf", "peaking", "peaking", "highshelf"];
    const bands = types.map((type) => new BiquadFilterNode(context, { type, Q: 1 }));
    this.shape(bands, lane);
    if (lane.lowCut > 0) bands.push(new BiquadFilterNode(context, { type: "highpass", frequency: lane.lowCut, Q: 20 * Math.log10(Math.SQRT1_2) }));
    const [size, phase] = [new Float32Array(frequencies.length), new Float32Array(frequencies.length)];
    for (const band of bands) {
      band.getFrequencyResponse(frequencies, size, phase);
      size.forEach((value, i) => void (sum[i] += 20 * Math.log10(Math.max(1e-6, value))));
    }
    return sum;
  }

  close() {
    void this.context?.close();
    this.context = null;
    this.master = null;
    this.strips.clear();
  }
}
