// A fixed clock lets every fork compare the same experiment.
export const exampleTime = Date.parse("2026-12-02T17:00:00Z");
const minute = 60_000;
const post = (id, author, minutesAgo, kind, text, details = {}) => ({
  id,
  author,
  kind,
  text,
  created: exampleTime - minutesAgo * minute,
  replies: 0,
  positions: [],
  closed: false,
  deadline: null,
  ...details,
});

export const examplePosts = [
  post(
    "music",
    "Nikki",
    5,
    "note",
    "That song from the end of our call is still stuck in my head.",
    { replies: 3 },
  ),
  post(
    "listen",
    "Chris",
    80,
    "request",
    "Can someone listen to a two-minute voice note before our next call?",
  ),
  post(
    "walk",
    "Ari",
    30,
    "invitation",
    "Walk around Lake Merritt in half an hour?",
    { deadline: exampleTime + 30 * minute },
  ),
  post(
    "tutors",
    "Nikki",
    120,
    "question",
    "When should an AI tutor let a student struggle?",
    {
      replies: 2,
      positions: [
        "Give a hint early. A student can mistake feeling stuck for being incapable.",
        "Leave room to struggle. Finding a way through is part of the learning.",
      ],
    },
  ),
  post(
    "borrow",
    "Sam",
    190,
    "request",
    "Does anyone have folding chairs for tonight’s salon?",
    {
      replies: 1,
      deadline: exampleTime + 240 * minute,
    },
  ),
];
