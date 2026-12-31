/*
 * What a controller in C checks before it takes a calibration: two of the three engineers signed it, it is for this kind of
 * controller, and it is newer than the one it has. The same rules as calibration.rs, and the same files.
 *
 * It needs the library shrincs (https://github.com/bitcoin-2050/shrincs), which allocates nothing and asks for no system:
 *
 *     cc -std=c99 -O2 -Ishrincs/include controller.c shrincs/src/shrincs.c -o controller
 *     ./controller <unit> <team.keys> <image> [version that is installed]
 *
 * Copy calibration_check in your firmware. The image may stay where it is, in a flash that is read as memory.
 */
#include <shrincs.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#define MARK "CALIB v1"
#define MARK_BYTES 8u
#define UNIT_BYTES 16u
#define VERSION_AT (MARK_BYTES + UNIT_BYTES)
#define LENGTH_AT (VERSION_AT + 4u)
#define HEAD_BYTES (LENGTH_AT + 4u)
#define TEAM_SIZE 3u
#define NEEDED 2u
#define SIGNED_BYTES (1u + SHRINCS_SIGNATURE_MAX_BYTES)
#define MOST_CALIBRATION_BYTES (4u << 20)

/* The same words as CONTEXT in calibration.rs. */
static const unsigned char CONTEXT[] = "calibration of my-company v1";
#define CONTEXT_BYTES (sizeof CONTEXT - 1u)

typedef enum calibration_answer {
    CALIBRATION_GOOD = 0,
    CALIBRATION_NOT_ONE,
    CALIBRATION_FOR_ANOTHER_UNIT,
    CALIBRATION_BAD_SIGNATURE,
    CALIBRATION_TOO_FEW_ENGINEERS,
    CALIBRATION_NOT_NEWER
} calibration_answer;

typedef struct calibration {
    uint32_t version;
    const unsigned char *content;
    uint32_t content_bytes;
} calibration;

static uint32_t little_endian(const unsigned char bytes[4]) {
    return (uint32_t)bytes[0] | (uint32_t)bytes[1] << 8 | (uint32_t)bytes[2] << 16 | (uint32_t)bytes[3] << 24;
}

/* Counts the engineers who signed, or answers TEAM_SIZE + 1 when one of the signatures is bad. */
static unsigned count_engineers(const unsigned char *image, size_t signed_bytes, size_t image_bytes,
                                unsigned char team[TEAM_SIZE][SHRINCS_PUBLIC_KEY_BYTES]) {
    unsigned char has_signed[TEAM_SIZE] = {0};
    unsigned count = 0;
    for (size_t at = signed_bytes; at < image_bytes; at += SIGNED_BYTES) {
        unsigned engineer = image[at];
        if (engineer >= TEAM_SIZE) {
            return TEAM_SIZE + 1u;
        }
        shrincs_status status = shrincs_verify(shrincs_engine_fastest(), image, signed_bytes, image + at + 1,
                                               SHRINCS_SIGNATURE_MAX_BYTES, CONTEXT, CONTEXT_BYTES, team[engineer],
                                               SHRINCS_PUBLIC_KEY_BYTES, NULL, NULL);
        if (status != SHRINCS_OK) {
            return TEAM_SIZE + 1u;
        }
        /* The same engineer twice counts once. */
        count += !has_signed[engineer];
        has_signed[engineer] = 1;
    }
    return count;
}

static int is_for(const unsigned char *written, const char *unit) {
    size_t length = strlen(unit);
    if (length > UNIT_BYTES || memcmp(written, unit, length) != 0) {
        return 0;
    }
    for (size_t at = length; at < UNIT_BYTES; at++) {
        if (written[at] != 0) {
            return 0;
        }
    }
    return 1;
}

/* `installed` is the version in use, 0 when there is none: give your first calibration the version 1. Do not take it from the small record
 * alone, where one bit makes an older version of it: call this function with 0 on both halves of your flash, and keep the highest. */
calibration_answer calibration_check(const unsigned char *image, size_t image_bytes, const char *unit,
                                     unsigned char team[TEAM_SIZE][SHRINCS_PUBLIC_KEY_BYTES], uint32_t installed,
                                     calibration *found) {
    if (image_bytes < HEAD_BYTES || memcmp(image, MARK, MARK_BYTES) != 0) {
        return CALIBRATION_NOT_ONE;
    }
    uint32_t content_bytes = little_endian(image + LENGTH_AT);
    if (content_bytes == 0 || content_bytes > MOST_CALIBRATION_BYTES || content_bytes > image_bytes - HEAD_BYTES) {
        return CALIBRATION_NOT_ONE;
    }
    size_t signed_bytes = HEAD_BYTES + (size_t)content_bytes;
    size_t signature_bytes = image_bytes - signed_bytes;
    if (signature_bytes % SIGNED_BYTES != 0 || signature_bytes > TEAM_SIZE * SIGNED_BYTES) {
        return CALIBRATION_NOT_ONE;
    }
    unsigned engineers = count_engineers(image, signed_bytes, image_bytes, team);
    if (engineers > TEAM_SIZE) {
        return CALIBRATION_BAD_SIGNATURE;
    }
    if (engineers < NEEDED) {
        return CALIBRATION_TOO_FEW_ENGINEERS;
    }
    /* Only now is the head believed. */
    if (!is_for(image + MARK_BYTES, unit)) {
        return CALIBRATION_FOR_ANOTHER_UNIT;
    }
    found->version = little_endian(image + VERSION_AT);
    if (found->version <= installed) {
        return CALIBRATION_NOT_NEWER;
    }
    found->content = image + HEAD_BYTES;
    found->content_bytes = content_bytes;
    return CALIBRATION_GOOD;
}

/* From here on, what a computer needs to try it: a controller has its keys and its image in memory. */

static const char *const ANSWERS[] = {
    "good",
    "this is no calibration, or it was cut",
    "it is for another kind of controller",
    "an engineer did not sign this, as it is here",
    "2 engineers must sign it",
    "a version as new is installed already",
};

/* Reads at most `most` bytes, and one more to tell a longer file. */
static size_t read_file(const char *path, unsigned char *bytes, size_t most) {
    FILE *file = fopen(path, "rb");
    if (file == NULL) {
        return 0;
    }
    size_t length = fread(bytes, 1, most, file);
    int is_longer = fgetc(file) != EOF;
    fclose(file);
    return is_longer ? 0 : length;
}

/* A line for each engineer, 96 digits, as `calibration-gate team` writes them. */
static int read_team(const char *path, unsigned char team[TEAM_SIZE][SHRINCS_PUBLIC_KEY_BYTES]) {
    FILE *file = fopen(path, "r");
    if (file == NULL) {
        return 0;
    }
    int is_read = 1;
    for (unsigned key = 0; key < TEAM_SIZE && is_read; key++) {
        for (unsigned at = 0; at < SHRINCS_PUBLIC_KEY_BYTES && is_read; at++) {
            unsigned byte = 0;
            is_read = fscanf(file, "%2x", &byte) == 1;
            team[key][at] = (unsigned char)byte;
        }
    }
    fclose(file);
    return is_read;
}

int main(int count, char **words) {
    static unsigned char image[HEAD_BYTES + MOST_CALIBRATION_BYTES + TEAM_SIZE * SIGNED_BYTES];
    unsigned char team[TEAM_SIZE][SHRINCS_PUBLIC_KEY_BYTES];
    calibration found = {0, NULL, 0};
    if (count < 4 || count > 5) {
        fprintf(stderr, "usage: controller <unit> <team.keys> <image> [version that is installed]\n");
        return 2;
    }
    if (!read_team(words[2], team)) {
        fprintf(stderr, "%s: the keys of the team cannot be read\n", words[2]);
        return 2;
    }
    size_t image_bytes = read_file(words[3], image, sizeof image);
    uint32_t installed = count == 5 ? (uint32_t)strtoul(words[4], NULL, 10) : 0;
    calibration_answer answer = calibration_check(image, image_bytes, words[1], team, installed, &found);
    if (answer != CALIBRATION_GOOD) {
        printf("refused: %s\n", ANSWERS[answer]);
        return 1;
    }
    printf("version %u, %u bytes: good\n", (unsigned)found.version, (unsigned)found.content_bytes);
    return 0;
}
