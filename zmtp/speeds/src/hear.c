/* What `zmtp-speeds hear` does, with libzmq, the C library that most programs use, as it comes: no option changed.
 *
 *     cc -O3 hear.c -lzmq -o hear-with-libzmq
 *     hear-with-libzmq <address> <bytes in each> <messages>
 */
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

#include <zmq.h>

#define PARTS_IN_A_MESSAGE 3
/* A topic and a number are below. */
#define SMALLEST_ROOM_BYTES 64

static int stop(const char *what)
{
    fprintf(stderr, "hear-with-libzmq: %s: %s\n", what, zmq_strerror(zmq_errno()));
    return EXIT_FAILURE;
}

int main(int count_of_words, char **words)
{
    if (count_of_words != 4) {
        fprintf(stderr, "usage: hear-with-libzmq <address> <bytes in each> <messages>\n");
        return EXIT_FAILURE;
    }
    char address[128];
    snprintf(address, sizeof address, "tcp://%s", words[1]);
    const size_t room_bytes = SMALLEST_ROOM_BYTES + (size_t)atoll(words[2]);
    const long long messages = atoll(words[3]);

    void *context = zmq_ctx_new();
    void *subscriber = zmq_socket(context, ZMQ_SUB);
    if (zmq_setsockopt(subscriber, ZMQ_SUBSCRIBE, "", 0) != 0 || zmq_connect(subscriber, address) != 0) {
        return stop(address);
    }

    unsigned char *room = malloc(room_bytes);
    if (room == NULL) {
        fprintf(stderr, "hear-with-libzmq: no memory for %zu bytes\n", room_bytes);
        return EXIT_FAILURE;
    }
    uint64_t sum = 0;
    for (long long parts = messages * PARTS_IN_A_MESSAGE; parts > 0; parts--) {
        const int bytes = zmq_recv(subscriber, room, room_bytes, 0);
        if (bytes < 0) {
            return stop("a message");
        }
        sum += (uint64_t)bytes + (bytes > 0 ? room[0] : 0);
    }
    printf("%lld messages, sum %llu\n", messages, (unsigned long long)sum);
    free(room);
    zmq_close(subscriber);
    zmq_ctx_term(context);
    return EXIT_SUCCESS;
}
