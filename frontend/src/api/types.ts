export interface TimerState {
  is_running: boolean;
  seconds: number;
}

export interface CharacterOut {
  name: string;
  description: string;
  icon_path: string;
  alignment: string;
  category?: string;
}

export type DeathCause = "night" | "day" | "executed" | "exiled";

/** When and how a player died: night 2 is the one after day 1. */
export interface Death {
  cause: DeathCause;
  number: number;
}

export interface PlayerOut {
  name: string;
  character: CharacterOut;
  /** What they really are, when it isn't what they believe (the Drunk). */
  true_character?: string;
  alignment: string;
  is_alive: boolean;
  death?: Death | null;
  has_used_dead_vote: boolean;
  status_effects: string[];
}

export interface ChoppingBlock {
  player_name: string;
  votes: number | null;
}

/** A scene effect (lights + sound) currently playing on the physical rig. */
export interface ActiveEffect {
  /** Increments on every trigger; replay the visual when this changes. */
  id: number;
  scene: string;
  duration_ms: number;
}

/** A nomination vote being tallied live (hands going around the circle). */
export interface VoteInProgress {
  player_name: string;
  nominator?: string | null;
  /** The nominee is a traveler: a call for exile, not an execution vote. */
  is_exile?: boolean;
  voters: string[];
  /** What their votes count for (a Bureaucrat's or Thief's pick isn't one). */
  votes?: number;
}

export interface Nomination {
  player_name: string;
  nominator?: string | null;
  votes: number;
}

export interface GameState {
  game_id?: string;
  script_name: string;
  players: PlayerOut[];
  living_player_count: number;
  execution_threshold: number;
  /** False with a Voudon in play, when a single vote is enough. */
  majority_required?: boolean;
  exile_threshold?: number;
  dead_players_with_vote: string[];
  current_night_step: string;
  is_first_night: boolean;
  phase?: "day" | "night";
  day_number?: number;
  chopping_block: ChoppingBlock | null;
  /** Vote count where nominations tied (the tie stands all day); null otherwise. */
  tied_votes?: number | null;
  /** Votes a new nomination needs right now to take the block. */
  votes_to_take_block?: number;
  vote_in_progress?: VoteInProgress | null;
  /** Night deaths the storyteller hasn't announced yet: secret until then. */
  deaths_to_announce?: string[];
  nominations_today?: Nomination[];
  nominations_closed?: boolean;
  eligible_voters?: string[];
  /** Executed today, and what it did to them. */
  executed_today?: string | null;
  execution_result?: "died" | "survived" | "appears_dead" | null;
  winner?: string | null;
  /** Why the game ended. A secret until there is a winner. */
  game_over?: { winner: string; why: string } | null;
  /** Whose characters to show after the game, in the order revealed. */
  revealed_players?: string[];
  active_effect: ActiveEffect | null;
  timer: TimerState;
}

export function isNightPhase(state: GameState): boolean {
  // Prefer the first-class phase; fall back to the bookmark for old backends.
  if (state.phase) return state.phase === "night";
  const step = state.current_night_step;
  return step !== "Dawn" && step !== "";
}

/**
 * The town as the room should see it: overnight deaths stay secret until the
 * storyteller announces them. Once nominations are under way the deaths are
 * treated as public, so a skipped announcement can't hide them all day.
 */
export function hideUnannouncedDeaths(state: GameState): {
  players: PlayerOut[];
  executionThreshold: number;
} {
  const secret = new Set(
    state.nominations_today?.length || state.chopping_block
      ? []
      : state.deaths_to_announce,
  );
  if (secret.size === 0) {
    return {
      players: state.players,
      executionThreshold: state.execution_threshold,
    };
  }
  const players = state.players.map((p) =>
    secret.has(p.name) ? { ...p, is_alive: true } : p,
  );
  const living = players.filter((p) => p.is_alive).length;
  return {
    players,
    executionThreshold:
      state.majority_required === false
        ? state.execution_threshold
        : Math.ceil(living / 2),
  };
}
