import type { ChoppingBlock, VoteInProgress } from "@/api/types";

interface VoteTallyDisplayProps {
  vote: VoteInProgress;
  executionThreshold: number;
  /** Support needed when the vote is a call for exile. */
  exileThreshold?: number;
  block: ChoppingBlock | null;
  /** Vote count where earlier nominations tied (stands all day), if any. */
  tiedVotes?: number | null;
  /** Backend-computed votes needed to take the block right now. */
  votesToTakeBlock?: number;
}

// Shown while the storyteller tallies a vote: the nominee, the count climbing
// as hands go up, and the number to beat. Takes over from the player list /
// chopping block until the vote is confirmed or cancelled.
export function VoteTallyDisplay({
  vote,
  executionThreshold,
  exileThreshold,
  block,
  tiedVotes,
  votesToTakeBlock,
}: VoteTallyDisplayProps) {
  const count = vote.votes ?? vote.voters.length;
  const exileTarget = vote.is_exile ? exileThreshold : undefined;
  // The standing count to beat: the current block's votes, or the count a
  // previous tie locked in for the day.
  const standing = block?.votes ?? tiedVotes ?? null;
  const target =
    exileTarget ??
    votesToTakeBlock ??
    (standing != null
      ? Math.max(executionThreshold, standing + 1)
      : executionThreshold);
  const reached = count >= target;
  const subtitle =
    exileTarget != null
      ? `${exileTarget} to exile`
      : standing != null
      ? `${standing} ties · ${target} takes the block`
      : `${executionThreshold} to convict`;

  return (
    <div
      className="flex flex-col items-center text-center mt-4 animate-in fade-in duration-500"
      style={{
        fontFamily:
          "'Palatino Linotype', Palatino, 'Book Antiqua', Georgia, serif",
      }}
    >
      <div className="text-red-100/50 text-[22px] tracking-widest uppercase">
        {vote.is_exile ? "call for exile:" : "on trial:"}
      </div>
      <div className="text-[100px] leading-tight tracking-wide bg-gradient-to-b from-[#FF0000] to-[#690000] bg-clip-text text-transparent">
        {vote.player_name}
      </div>
      {vote.nominator && (
        <div className="text-red-100/50 text-[22px] tracking-widest uppercase">
          {vote.is_exile ? "called" : "nominated"} by {vote.nominator}
        </div>
      )}
      <div
        // Remount per count so the number pops on every raised hand.
        key={count}
        className={`text-[160px] leading-none tracking-wide animate-in zoom-in-75 duration-300 ${
          reached ? "text-red-500" : "text-red-100/80"
        }`}
      >
        {count}
      </div>
      <div className="text-red-100/50 text-[22px] tracking-widest uppercase mt-2">
        {subtitle}
      </div>
    </div>
  );
}
