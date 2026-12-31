import { type CSSProperties, useState } from "react";
import { iconUrl } from "@/api/client";
import type { GameState, PlayerOut } from "@/api/types";
import { Strike } from "./Marks";
import { fit } from "./town";

/** Before the first night. */
export function Title({ state }: { state: GameState | null }) {
  const players = state?.players.length ?? 0;
  const script = (state?.script_name ?? "")
    .split("_")
    .map((word) => (word === "and" ? word : word.charAt(0).toUpperCase() + word.slice(1)))
    .join(" ");
  return (
    <div className="moment">
      <h1>Death’s Door</h1>
      {players > 0 && (
        <p>
          {script}, {players} {players === 1 ? "player" : "players"}
        </p>
      )}
    </div>
  );
}

function Fallen({ names }: { names: string[] }) {
  // Each takes 1.2 times its size, and a line and some space go below them.
  const most = Math.min(190, 600 / (names.length * 1.2));
  const size = Math.min(...names.map((name) => fit(name, most, 1700)));
  return (
    <div className="fallen" style={{ "--size": size } as CSSProperties}>
      {names.map((name) => (
        <div key={name}>
          {name}
          <Strike />
        </div>
      ))}
    </div>
  );
}

/** The town learns of a death. It has the wall for a few seconds. */
export function News({ dead, onEnd }: { dead: PlayerOut[]; onEnd: () => void }) {
  const names = dead.map((p) => p.name);
  const how = dead.every((p) => p.death?.cause === "night")
    ? "died in the night"
    : dead.every((p) => p.death?.cause === "exiled")
      ? `${names.length > 1 ? "were" : "was"} exiled`
      : "died";
  return (
    <div className="moment news" onAnimationEnd={(e) => e.animationName === "leave" && onEnd()}>
      <Fallen names={names} />
      <p>{how}</p>
    </div>
  );
}

/** The day is over, until night falls. */
export function Over({ state }: { state: GameState }) {
  const name = state.executed_today;
  if (!name) {
    return (
      <div className="moment">
        <h1>Nobody</h1>
        <p>was executed today</p>
      </div>
    );
  }
  const survived = state.execution_result === "survived";
  return (
    <div className="moment">
      {survived ? <h1>{name}</h1> : <Fallen names={[name]} />}
      <p>was executed{survived && ", but did not die"}</p>
    </div>
  );
}

/** How large a revealed player is, with the space round them. */
const REVEALED = [230, 236];

/** Someone revealed, who moves over as others join them. */
function Revealed({ player, at, wait }: { player: PlayerOut; at: number[]; wait: number }) {
  // After those already there have made room. Settled when they are revealed,
  // whoever comes later.
  const [delay] = useState(`${220 + wait * 90}ms`);
  const character = player.true_character ?? player.character.name;
  const icon = `${character.toLowerCase().replaceAll(" ", "")}.png`;
  const translate = at.map((to, i) => `calc(${to * REVEALED[i]} * var(--u))`).join(" ");
  return (
    <li className={player.alignment === "evil" ? "evil" : ""} style={{ translate, animationDelay: delay }}>
      <img src={iconUrl(icon)} alt="" />
      <span className="name" style={{ "--size": fit(player.name, 44, 220) } as CSSProperties}>
        {player.name}
      </span>
      <span className="role">{character}</span>
    </li>
  );
}

/** Who won and why, and who was who as the storyteller reveals them. */
export function Ending({ state }: { state: GameState }) {
  const good = state.winner === "good";
  const revealed = (state.revealed_players ?? []).flatMap(
    (name) => state.players.find((p) => p.name === name) ?? [],
  );
  // In as few rows as fit, to keep them high on the wall.
  const rows = Math.max(Math.ceil(revealed.length / 8), 1);
  const columns = Math.ceil(revealed.length / rows);
  const [shown, setShown] = useState({ now: revealed.length, before: 0 });
  if (shown.now !== revealed.length) setShown({ now: revealed.length, before: shown.now });
  /** Where someone is, from the middle of the top: the last row is centred too. */
  const place = (i: number) => {
    const row = Math.floor(i / columns);
    const inRow = Math.min(columns, revealed.length - row * columns);
    return [(i % columns) - inRow / 2, row];
  };
  return (
    <div className={`moment ending ${revealed.length > 0 ? "with-players" : ""}`}>
      <h1 className={good ? "good" : ""}>{good ? "Good wins" : "Evil wins"}</h1>
      {/* The storyteller may have ruled otherwise than the rules suggest. */}
      {state.game_over?.winner === state.winner && <p>{state.game_over?.why}</p>}
      {revealed.length > 0 && (
        <ul style={{ height: `calc(${rows * REVEALED[1]} * var(--u))` }}>
          {revealed.map((player, i) => (
            <Revealed
              key={player.name}
              player={player}
              at={place(i)}
              wait={Math.max(i - shown.before, 0)}
            />
          ))}
        </ul>
      )}
    </div>
  );
}
