(ns mdt.feed)

;; Vectors of strings and integers have a shared JSON / EDN representation.
(defn following [window] [1 "following" window []])
(defn boost [signal points plan]
  (update plan 3 conj ["boost" signal points]))
(defn per-author [limit plan]
  (update plan 3 conj ["per-author" limit]))
(defn take-first [limit plan]
  (update plan 3 conj ["take" limit]))
