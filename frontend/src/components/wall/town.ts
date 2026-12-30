import type { DeathCause, GameState, PlayerOut } from "@/api/types";
import { hideUnannouncedDeaths, isNightPhase } from "@/api/types";

/** What the wall shows. Only what the whole town may know goes on it. */
export type Scene = "title" | "dark" | "day" | "vote" | "over" | "ending";

export function sceneOf(state: GameState): Scene {
  if (state.winner) return "ending";
  if (isNightPhase(state)) {
    // Until the first night starts, the title says that the wall works.
    const waiting = state.is_first_night && state.current_night_step === "Dusk";
    return waiting ? "title" : "dark";
  }
  if (state.vote_in_progress) return "vote";
  const closed = state.nominations_closed ?? false;
  // A Judge can close nominations with someone still on the block.
  return closed && !state.chopping_block ? "over" : "day";
}

export interface Town {
  players: PlayerOut[];
  alive: number;
  /** Dead players who can still vote once. */
  deadVotes: number;
  /** Votes the next nominee needs. */
  needed: number;
}

export function townOf(state: GameState): Town {
  const { players, executionThreshold } = hideUnannouncedDeaths(state);
  const secret = players !== state.players;
  const ghosts = players.filter((p) => !p.is_alive && !p.has_used_dead_vote);
  return {
    players,
    alive: players.filter((p) => p.is_alive).length,
    deadVotes: ghosts.length,
    needed: secret
      ? executionThreshold
      : (state.votes_to_take_block ?? executionThreshold),
  };
}

/** Who the town learns has died between two states of the same game. */
export function newlyDead(before: GameState, after: GameState): PlayerOut[] {
  if (before.game_id !== after.game_id || isNightPhase(after)) return [];
  const alive = new Set(
    townOf(before)
      .players.filter((p) => p.is_alive)
      .map((p) => p.name),
  );
  return townOf(after).players.filter(
    // An execution has the wall to itself anyway.
    (p) => !p.is_alive && alive.has(p.name) && p.death?.cause !== "executed",
  );
}

function list(parts: string[]): string {
  return `${parts.slice(0, -1).join(", ")} and ${parts[parts.length - 1]}`;
}

export const votes = (count: number) => `${count} vote${count === 1 ? "" : "s"}`;

/** About how wide a name is, for each unit of its size. */
export const breadth = (name: string) => Math.max(name.length, 1) * 0.55;

/** The largest size, up to `most`, at which a name fits. */
export const fit = (name: string, most: number, width: number) =>
  Math.min(most, width / breadth(name));

const CAUSES: Record<DeathCause, (number: number) => string> = {
  night: (number) => `Night ${number}`,
  day: (number) => `Died day ${number}`,
  executed: (number) => `Executed day ${number}`,
  exiled: (number) => `Exiled day ${number}`,
};

/** When a dead player died, in a few words. */
export function epitaph({ death }: PlayerOut): string {
  return death ? CAUSES[death.cause](death.number) : "Dead";
}

/**
 * How many of each type a game this size starts with. From the number of
 * players alone, so it gives away nothing about this game.
 */
export function usualTypes(players: PlayerOut[]): string | null {
  const seated = players.filter((p) => p.character.category !== "traveler");
  const count = seated.length;
  if (count < 5 || count > 15) return null;
  const small = count < 7;
  const outsiders = small ? count - 5 : (count - 7) % 3;
  const minions = small ? 1 : Math.floor((count - 7) / 3) + 1;
  const townsfolk = count - outsiders - minions - 1;
  // A number stays on the line of what it counts.
  const parts = [`${townsfolk}\u00a0Townsfolk`];
  if (outsiders) parts.push(`${outsiders}\u00a0Outsider${outsiders > 1 ? "s" : ""}`);
  parts.push(`${minions}\u00a0Minion${minions > 1 ? "s" : ""}`, "1\u00a0Demon");
  return `A game of ${count} usually starts with ${list(parts)}.`;
}

export interface Tally {
  count: number;
  needed: number;
  status: string;
}

/**
 * The circle as two rows, everyone still beside their neighbours. As on the
 * tablet it runs clockwise from just left of the bottom: up the left, across
 * the top and back along the bottom.
 */
export function flatten<T>(circle: T[]): [T[], T[]] {
  const below = Math.floor(circle.length / 2);
  const left = Math.ceil(below / 2);
  const top = circle.length - below;
  return [
    circle.slice(left, left + top),
    [...circle.slice(0, left).reverse(), ...circle.slice(left + top).reverse()],
  ];
}

/** How the open vote is going. */
export function tallyOf(state: GameState): Tally | null {
  const vote = state.vote_in_progress;
  if (!vote) return null;
  const count = vote.votes ?? vote.voters.length;
  const exile = vote.is_exile ?? false;
  const needed = exile ? (state.exile_threshold ?? 1) : townOf(state).needed;
  const who = vote.player_name;
  const more = needed - count;
  const does = exile
    ? `exile${more === 1 ? "s" : ""} ${who}`
    : `put${more === 1 ? "s" : ""} ${who} on the block`;
  const rival = state.chopping_block?.player_name;
  const level = state.chopping_block?.votes ?? state.tied_votes;
  if (more <= 0) return { count, needed, status: `Enough to ${does}` };
  if (!exile && level != null && level === count) {
    const status = `Level with ${rival ?? "the earlier tie"}. One more ${does}`;
    return { count, needed, status };
  }
  const word = more === 1 ? "vote" : "votes";
  return { count, needed, status: `${more} more ${word} ${does}` };
}

export function clock(seconds: number): string {
  const rest = (seconds % 60).toString().padStart(2, "0");
  return `${Math.floor(seconds / 60)}:${rest}`;
}
