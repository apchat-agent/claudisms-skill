#!/usr/bin/env python3
"""Train and evaluate slopcheck's averaged-perceptron POS tagger.

The input is CoNLL-U.  Only integer-ID tokens and the XPOS (PTB) column are
used.  The output is a small hash-keyed binary model consumed by src/tagger.rs
without a JSON/parser dependency at runtime.

The feature names are hashed with FNV-1a before serialization.  A model is:
  magic, tag table, feature count, then sorted (feature hash, sparse weights)
  records.  Each weight is an f32 and each feature stores (tag id, weight)
  pairs.  Feature hashes make the embedded model substantially smaller than a
  JSON dictionary while keeping feature extraction readable here and in Rust.
"""

from __future__ import annotations

import argparse
import random
import struct
import sys
from collections import defaultdict
from pathlib import Path


MAGIC = b"SLOPPOS1"
FNV_OFFSET = 14695981039346656037
FNV_PRIME = 1099511628211


def fnv1a(value: str) -> int:
    result = FNV_OFFSET
    for byte in value.encode("utf-8"):
        result ^= byte
        result = (result * FNV_PRIME) & 0xFFFFFFFFFFFFFFFF
    return result


def word_shape(word: str) -> str:
    shape = []
    last = None
    for char in word:
        if char.isupper():
            current = "X"
        elif char.islower():
            current = "x"
        elif char.isdigit():
            current = "d"
        else:
            current = char
        if current != last:
            shape.append(current)
            last = current
    return "".join(shape)


def shape_short(word: str) -> str:
    return "".join(
        "X" if char.isupper() else "x" if char.islower() else "d" if char.isdigit() else char
        for char in word
    )[:12]


def token_features(sentence: list[str], tags: list[str], index: int) -> list[str]:
    word = sentence[index]
    lower = word.lower()
    prev = tags[index - 1] if index else "-BOS-"
    prev2 = tags[index - 2] if index > 1 else "-BOS2-"
    prev_word = sentence[index - 1].lower() if index else "-BOS-"
    prev2_word = sentence[index - 2].lower() if index > 1 else "-BOS2-"
    next_word = sentence[index + 1].lower() if index + 1 < len(sentence) else "-EOS-"
    next2_word = sentence[index + 2].lower() if index + 2 < len(sentence) else "-EOS2-"

    features = [
        "bias",
        "w=" + word,
        "l=" + lower,
        "p1=" + lower[:1],
        "p2=" + lower[:2],
        "p3=" + lower[:3],
        "s1=" + lower[-1:],
        "s2=" + lower[-2:],
        "s3=" + lower[-3:],
        "shape=" + word_shape(word),
        "shape-short=" + shape_short(word),
        "prev=" + prev,
        "prev2=" + prev2,
        "prevword=" + prev_word,
        "prev2word=" + prev2_word,
        "nextword=" + next_word,
        "next2word=" + next2_word,
        "nextsuffix2=" + next_word[-2:],
        "nextsuffix3=" + next_word[-3:],
        "prevtag-word=" + prev + ":" + lower,
        "prev2tag-prevtag=" + prev2 + ":" + prev,
        "prevtag-suffix3=" + prev + ":" + lower[-3:],
    ]
    if word.isdigit():
        features.append("isdigit")
    if any(char.isdigit() for char in word):
        features.append("has-digit")
    if "-" in word or "–" in word or "—" in word:
        features.append("hyphen")
    if word[:1].isupper():
        features.append("initial-upper")
    if word.isupper() and any(char.isalpha() for char in word):
        features.append("all-upper")
    if word.isalpha():
        features.append("alpha")
    if any(not char.isalnum() and char not in "'-–—" for char in word):
        features.append("punct")
    return features


def read_conllu(path: Path) -> list[tuple[list[str], list[str]]]:
    sentences: list[tuple[list[str], list[str]]] = []
    words: list[str] = []
    gold: list[str] = []

    def finish() -> None:
        if words:
            sentences.append((words.copy(), gold.copy()))
            words.clear()
            gold.clear()

    with path.open(encoding="utf-8") as source:
        for line in source:
            line = line.rstrip("\n")
            if not line:
                finish()
                continue
            if line.startswith("#"):
                continue
            fields = line.split("\t")
            if len(fields) < 5 or "-" in fields[0] or "." in fields[0]:
                continue
            if fields[4] == "_":
                raise ValueError(f"missing XPOS at {path}:{fields[0]}")
            words.append(fields[1])
            gold.append(fields[4])
    finish()
    return sentences


class AveragedPerceptron:
    def __init__(self, classes: list[str]) -> None:
        self.classes = classes
        self.weights: dict[str, dict[str, float]] = defaultdict(dict)
        self.totals: dict[tuple[str, str], float] = defaultdict(float)
        self.timestamps: dict[tuple[str, str], int] = defaultdict(int)
        self.step = 0

    def score(self, features: list[str]) -> dict[str, float]:
        scores = {tag: 0.0 for tag in self.classes}
        for feature in features:
            for tag, weight in self.weights.get(feature, {}).items():
                scores[tag] += weight
        return scores

    def predict(self, features: list[str]) -> str:
        scores = self.score(features)
        # max() is stable, so class order resolves exact score ties.
        return max(self.classes, key=lambda tag: scores[tag])

    def update_weight(self, feature: str, tag: str, change: float) -> None:
        key = (feature, tag)
        weight = self.weights[feature].get(tag, 0.0)
        self.totals[key] += (self.step - self.timestamps[key]) * weight
        self.timestamps[key] = self.step
        self.weights[feature][tag] = weight + change

    def update(self, truth: str, guess: str, features: list[str]) -> None:
        if truth == guess:
            return
        for feature in features:
            self.update_weight(feature, truth, 1.0)
            self.update_weight(feature, guess, -1.0)

    def average(self) -> dict[str, dict[str, float]]:
        averaged: dict[str, dict[str, float]] = {}
        for feature, values in self.weights.items():
            kept: dict[str, float] = {}
            for tag, weight in values.items():
                key = (feature, tag)
                total = self.totals[key] + (self.step - self.timestamps[key]) * weight
                value = total / self.step if self.step else weight
                if abs(value) >= 0.01:
                    kept[tag] = value
            if kept:
                averaged[feature] = kept
        return averaged


def train(
    sentences: list[tuple[list[str], list[str]]],
    iterations: int,
    seed: int,
) -> tuple[AveragedPerceptron, list[str]]:
    classes = sorted({tag for _, tags in sentences for tag in tags})
    model = AveragedPerceptron(classes)
    order = list(range(len(sentences)))
    rng = random.Random(seed)
    for iteration in range(iterations):
        rng.shuffle(order)
        correct = 0
        total = 0
        for sentence_index in order:
            words, gold = sentences[sentence_index]
            predicted: list[str] = []
            for index, truth in enumerate(gold):
                model.step += 1
                features = token_features(words, predicted, index)
                guess = model.predict(features)
                model.update(truth, guess, features)
                predicted.append(guess)
                correct += guess == truth
                total += 1
        print(
            f"iteration {iteration + 1}/{iterations}: "
            f"token accuracy {correct / total:.4%}",
            file=sys.stderr,
        )
    return model, classes


def tag_sentence(model: AveragedPerceptron, words: list[str]) -> list[str]:
    tags: list[str] = []
    for index in range(len(words)):
        tags.append(model.predict(token_features(words, tags, index)))
    return tags


def accuracy(model: AveragedPerceptron, sentences: list[tuple[list[str], list[str]]]) -> tuple[int, int]:
    correct = 0
    total = 0
    for words, gold in sentences:
        predicted = tag_sentence(model, words)
        correct += sum(actual == guess for actual, guess in zip(gold, predicted))
        total += len(gold)
    return correct, total


def averaged_accuracy(
    averaged: dict[str, dict[str, float]],
    classes: list[str],
    sentences: list[tuple[list[str], list[str]]],
) -> tuple[int, int]:
    model = AveragedPerceptron(classes)
    model.weights = defaultdict(dict, averaged)
    return accuracy(model, sentences)


def write_model(path: Path, classes: list[str], averaged: dict[str, dict[str, float]]) -> int:
    records: dict[int, dict[int, float]] = {}
    class_ids = {tag: index for index, tag in enumerate(classes)}
    for feature, values in averaged.items():
        feature_hash = fnv1a(feature)
        if feature_hash in records:
            raise ValueError(f"FNV-1a feature hash collision: {feature!r}")
        records[feature_hash] = {
            class_ids[tag]: weight for tag, weight in values.items() if abs(weight) >= 0.01
        }

    with path.open("wb") as output:
        output.write(MAGIC)
        output.write(struct.pack("<H", len(classes)))
        for tag in classes:
            encoded = tag.encode("utf-8")
            output.write(struct.pack("<B", len(encoded)))
            output.write(encoded)
        output.write(struct.pack("<I", len(records)))
        for feature_hash in sorted(records):
            values = records[feature_hash]
            output.write(struct.pack("<QH", feature_hash, len(values)))
            for class_id, weight in sorted(values.items()):
                output.write(struct.pack("<Hf", class_id, weight))
    return path.stat().st_size


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--data", type=Path, default=Path("training/ud-english-ewt"))
    parser.add_argument("--output", type=Path, default=Path("vendor/ewt-tagger/model.bin"))
    parser.add_argument("--iterations", type=int, default=8)
    parser.add_argument("--seed", type=int, default=13)
    args = parser.parse_args()

    train_set = read_conllu(args.data / "en_ewt-ud-train.conllu")
    dev_set = read_conllu(args.data / "en_ewt-ud-dev.conllu")
    test_set = read_conllu(args.data / "en_ewt-ud-test.conllu")
    print(
        f"sentences: train={len(train_set)} dev={len(dev_set)} test={len(test_set)}",
        file=sys.stderr,
    )
    model, classes = train(train_set, args.iterations, args.seed)
    averaged = model.average()

    dev_correct, dev_total = averaged_accuracy(averaged, classes, dev_set)
    test_correct, test_total = averaged_accuracy(averaged, classes, test_set)
    print(f"dev: {dev_correct}/{dev_total} = {dev_correct / dev_total:.4%}")
    print(f"test: {test_correct}/{test_total} = {test_correct / test_total:.4%}")
    print(f"features: {len(averaged)}")
    args.output.parent.mkdir(parents=True, exist_ok=True)
    size = write_model(args.output, classes, averaged)
    print(f"model: {args.output} ({size} bytes)")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
