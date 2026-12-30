import { useEffect, useState } from "react";
import type { GameState, PlayerOut } from "@/api/types";
import { EffectOverlay } from "@/components/effects/EffectOverlay";
import { Day, Vote } from "@/components/wall/Day";
import { Ending, News, Over, Title } from "@/components/wall/Moments";
import { newlyDead, sceneOf } from "@/components/wall/town";
import { useGameState } from "@/hooks/useGameState";
import "@/components/wall/wall.css";

/** What the last change told the town, which the state itself doesn't say. */
interface Recent {
  state: GameState | null;
  dead: PlayerOut[];
  timeUp: boolean;
}

function follow(recent: Recent, state: GameState | null): Recent {
  const before = recent.state;
  if (!state || !before) return { state, dead: [], timeUp: false };
  const day = sceneOf(state) === "day";
  const dead = newlyDead(before, state);
  const ranOut = before.timer.is_running && !state.timer.is_running;
  const nominated = (s: GameState) => s.nominations_today?.length ?? 0;
  const movedOn = !day || nominated(state) !== nominated(before);
  return {
    state,
    // Deaths announced together are shown together.
    dead: day ? [...recent.dead, ...dead] : [],
    timeUp: state.timer.seconds === 0 && !movedOn && (ranOut || recent.timeUp),
  };
}

/** The page on the wall, for the whole room: dark at night, the town by day. */
export function OverlayPage() {
  useEffect(() => { document.title = "Death's Door"; }, []);
  const { state, status } = useGameState();
  const [recent, setRecent] = useState<Recent>({ state: null, dead: [], timeUp: false });
  if (recent.state !== state) setRecent(follow(recent, state));

  const scene = state ? sceneOf(state) : "title";
  const news = scene === "day" && recent.dead.length > 0;
  return (
    <div className="wall">
      {scene !== "dark" && <EffectOverlay effect={state?.active_effect ?? null} />}
      {scene !== "dark" && (
        <div className="stage" key={news ? "news" : scene}>
          {scene === "title" && <Title state={state} />}
          {news && (
            <News
              key={recent.dead.map((p) => p.name).join()}
              dead={recent.dead}
              onEnd={() => setRecent((now) => ({ ...now, dead: [] }))}
            />
          )}
          {state && scene === "day" && !news && <Day state={state} timeUp={recent.timeUp} />}
          {state && scene === "vote" && <Vote state={state} />}
          {state && scene === "over" && <Over state={state} />}
          {state && scene === "ending" && <Ending state={state} />}
        </div>
      )}
      {/* In a dark room even this would be a light. */}
      {status === "disconnected" && scene !== "dark" && (
        <div className="lost">No connection. Trying again.</div>
      )}
    </div>
  );
}
