;; Run with bb -cp algorithms algorithms/morning.clj
(ns morning
  (:require [mdt.feed :as feed]
            [cheshire.core :as json]))

(defn quieter [plan]
  (feed/boost "reply" -1 plan))

(defn morning []
  (->> (feed/following 1000)
       quieter
       (feed/boost "crs.land/o/music" 2)
       (feed/per-author 2)
       (feed/take-first 20)))

(println (json/generate-string (morning)))
