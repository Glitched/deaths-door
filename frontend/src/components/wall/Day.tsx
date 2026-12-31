import type { CSSProperties } from "react";
import type { GameState } from "@/api/types";
import { Seats } from "./Seats";
import { clock, fit, tallyOf, townOf, usualTypes, votes } from "./town";

/** What the server's timer says until someone sets it. */
const UNSET = 300;
/** The last half minute shows red. */
const HURRY = 30;

/** The town by day, with or without a vote. The bottom of the wall can be
 * hidden by whoever sits in front of it, so what matters is at the top, then the
 * players, then the rest. The players stay up while what is round them changes. */
export function Day({ state, timeUp }: { state: GameState; timeUp: boolean }) {
  const { players } = townOf(state);
  const vote = state.vote_in_progress;
  return (
    <>
      {vote ? <VoteHeader state={state} vote={vote} /> : <DayHeader state={state} timeUp={timeUp} />}
      {vote ? (
        <Seats
          players={players}
          marked={vote.player_name}
          markedAs="Nominated"
          voters={vote.voters}
          canVote={vote.is_exile ? undefined : state.eligible_voters}
        />
      ) : (
        <Seats players={players} marked={state.chopping_block?.player_name} markedAs="On the block" />
      )}
      {vote ? <VoteFooter state={state} vote={vote} /> : <DayFooter state={state} />}
    </>
  );
}

function DayHeader({ state, timeUp }: { state: GameState; timeUp: boolean }) {
  const town = townOf(state);
  const { seconds, is_running: running } = state.timer;
  const inUse = running || (seconds > 0 && seconds !== UNSET);
  const day = `Day ${state.day_number ?? 1}`;
  return (
    <header>
      <div className="aside">
        <Block state={state} needed={town.needed} />
      </div>
      <div className="middle">
        {inUse ? (
          <>
            <div className="day">{day}</div>
            <div
              className={`clock ${running ? "" : "paused"} ${seconds <= HURRY ? "hurry" : ""}`}
            >
              {clock(seconds)}
            </div>
          </>
        ) : timeUp ? (
          <>
            <div className="day">{day}</div>
            <div className="headline">Time’s up</div>
            <div className="line">Come back to the circle</div>
          </>
        ) : (
          <div className="day alone">{day}</div>
        )}
      </div>
      <div className="figures">
        <Figure value={town.alive} label="alive" />
        <Figure value={town.needed} label={town.needed === 1 ? "vote needed" : "votes needed"} />
        {town.deadVotes > 0 && (
          <Figure
            value={town.deadVotes}
            label={town.deadVotes === 1 ? "dead vote left" : "dead votes left"}
          />
        )}
      </div>
    </header>
  );
}

function DayFooter({ state }: { state: GameState }) {
  const nominations = state.nominations_today ?? [];
  return (
    <footer>
      {nominations.length > 0 ? (
        <>
          <span className="label">Nominated today</span>
          {nominations.map((n) => (
            <span key={n.player_name}>
              {n.player_name}
              <span className="label">
                {n.nominator && ` by ${n.nominator}`}, {votes(n.votes)}
              </span>
            </span>
          ))}
        </>
      ) : (
        <span className="label">{usualTypes(state.players)}</span>
      )}
    </footer>
  );
}

function Figure({ value, label }: { value: number; label: string }) {
  return (
    <div>
      <div className="value" key={value}>
        {value}
      </div>
      <div className="label">{label}</div>
    </div>
  );
}

function Headline({ name }: { name: string }) {
  const size = { "--size": fit(name, 84, 560) } as CSSProperties;
  return (
    <div className="headline red" style={size}>
      {name}
    </div>
  );
}

function Block({ state, needed }: { state: GameState; needed: number }) {
  const block = state.chopping_block;
  if (block) {
    const beaten = `${votes(needed)} to replace them`;
    return (
      <section key={block.player_name}>
        <div className="label">On the block</div>
        <Headline name={block.player_name} />
        <div className="line">
          {block.votes != null
            ? `${votes(block.votes)}. A tie frees them, and it takes ${beaten}.`
            : `It takes ${beaten}.`}
        </div>
      </section>
    );
  }
  if (state.executed_today) {
    // A living Butcher may nominate again after an execution.
    return <p className="line">{state.executed_today} was executed. One more may be nominated.</p>;
  }
  if (state.tied_votes != null) {
    return (
      <section key="tie">
        <div className="headline">Nobody is on the block</div>
        <div className="line">
          There was a tie on {votes(state.tied_votes)}, so the next nominee needs {needed}.
        </div>
      </section>
    );
  }
  return null;
}

interface VoteProps {
  state: GameState;
  vote: NonNullable<GameState["vote_in_progress"]>;
}

function VoteHeader({ state, vote }: VoteProps) {
  const tally = tallyOf(state);
  if (!tally) return null;
  const by = vote.nominator === vote.player_name ? "themself" : vote.nominator;
  return (
    <header>
      <div className="aside">
        <Headline name={vote.player_name} />
        <div className="line">
          {vote.is_exile ? "A call for exile" : by ? `Nominated by ${by}` : "Nominated"}
        </div>
      </div>
      <div className="middle">
        {/* Remounted for each count, so that the number moves with every hand. */}
        <div
          key={tally.count}
          className={`count ${tally.count >= tally.needed ? "reached" : ""}`}
        >
          {tally.count}
        </div>
        <div className="line">of {tally.needed} needed</div>
      </div>
      <div className="status">{tally.status}.</div>
    </header>
  );
}

function VoteFooter({ state, vote }: VoteProps) {
  const block = state.chopping_block;
  return (
    <footer>
      {vote.is_exile ? (
        <span>Everyone may vote, dead or alive. It uses no dead votes.</span>
      ) : (
        block && (
          <span>
            {block.player_name} is on the block
            {block.votes != null && ` with ${votes(block.votes)}`}.
          </span>
        )
      )}
    </footer>
  );
}
