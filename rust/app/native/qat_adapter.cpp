// Thin C ABI adapter for the pinned Unsloth llama.cpp binary; no service or subprocess.
#define WIN32_LEAN_AND_MEAN
#include <windows.h>
#include "llama.h"
#include <algorithm>
#include <cstring>
#include <memory>
#include <string>
#include <thread>
#include <vector>

namespace {
constexpr DWORD local_search = LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR | LOAD_LIBRARY_SEARCH_SYSTEM32;
template<typename Fn> Fn resolve(HMODULE module, const char * name) {
    return reinterpret_cast<Fn>(GetProcAddress(module, name));
}
#define REQUIRED(module, symbol) const auto symbol = resolve<decltype(&::symbol)>(module, #symbol); if (!symbol) return -2
void discard_log(ggml_log_level, const char *, void *) {}
struct Libraries {
    HMODULE ggml = nullptr, llama = nullptr;
    bool registered = false;
    explicit Libraries(const std::wstring & dir) {
        ggml = LoadLibraryExW((dir + L"\\ggml.dll").c_str(), nullptr, local_search);
        llama = LoadLibraryExW((dir + L"\\llama.dll").c_str(), nullptr, local_search);
    }
};
using Event = void (*)(int);
using Cancel = int (*)();
// Constrain only the JSON envelope (not row values or their order). The Rust gate
// independently validates the emitted strings. Markdown and commentary never enter the envelope.
constexpr auto grammar = R"GBNF(root ::= ws "{" ws "\"steps\"" ws ":" ws "[" ws row ws "," ws row ws "]" ws "}"
row ::= "{" ws "\"label\"" ws ":" ws word ws "," ws "\"action\"" ws ":" ws word ws "," ws "\"target\"" ws ":" ws word ws "}"
word ::= "\"" [A-Za-z0-9:_-]+ "\""
ws ::= [ \t\r\n]*
)GBNF";
struct Callbacks { Cancel cancelled; };
bool stop_decode(void * data) { return static_cast<Callbacks *>(data)->cancelled() != 0; }
bool continue_load(float, void * data) { return !stop_decode(data); }
int run(const wchar_t * directory, const char * cpu_path, const char * model_path, const char * prompt,
        char * output, int capacity, unsigned cap, Event event, Cancel cancelled) {
    if (cap != 2048 && cap != 4096) return -10;
    static Libraries libs(directory); // Only the one application worker calls this entry point.
    if (!libs.ggml || !libs.llama) return -1;
    REQUIRED(libs.ggml, ggml_backend_load);
    REQUIRED(libs.llama, llama_backend_init);
    REQUIRED(libs.llama, llama_log_set);
    REQUIRED(libs.llama, llama_model_default_params);
    REQUIRED(libs.llama, llama_model_load_from_file);
    REQUIRED(libs.llama, llama_model_free);
    REQUIRED(libs.llama, llama_model_get_vocab);
    REQUIRED(libs.llama, llama_model_n_ctx_train);
    REQUIRED(libs.llama, llama_n_ctx);
    REQUIRED(libs.llama, llama_tokenize);
    REQUIRED(libs.llama, llama_context_default_params);
    REQUIRED(libs.llama, llama_init_from_model);
    REQUIRED(libs.llama, llama_free);
    REQUIRED(libs.llama, llama_sampler_init_greedy);
    REQUIRED(libs.llama, llama_sampler_init_grammar);
    REQUIRED(libs.llama, llama_sampler_chain_init);
    REQUIRED(libs.llama, llama_sampler_chain_default_params);
    REQUIRED(libs.llama, llama_sampler_chain_add);
    REQUIRED(libs.llama, llama_sampler_free);
    REQUIRED(libs.llama, llama_batch_get_one);
    REQUIRED(libs.llama, llama_decode);
    REQUIRED(libs.llama, llama_sampler_sample);
    REQUIRED(libs.llama, llama_vocab_is_eog);
    REQUIRED(libs.llama, llama_token_to_piece);

    if (!libs.registered) {
        llama_log_set(discard_log, nullptr);
        llama_backend_init();
        if (!ggml_backend_load(cpu_path)) return -3;
        libs.registered = true;
    }
    Callbacks callbacks{cancelled};
    auto mp = llama_model_default_params();
    mp.n_gpu_layers = 0;
    mp.load_mtp = false;
    mp.progress_callback = continue_load;
    mp.progress_callback_user_data = &callbacks;
    if (cancelled()) return -8;
    event(1);
    std::unique_ptr<llama_model, decltype(llama_model_free)> model(
        llama_model_load_from_file(model_path, mp), llama_model_free);
    if (!model) return -4;
    event(2);
    const auto vocab = llama_model_get_vocab(model.get());
    if (llama_model_n_ctx_train(model.get()) < static_cast<int32_t>(cap)) return -10;
    constexpr unsigned output_reserve = 512;
    std::vector<llama_token> tokens(cap - output_reserve);
    const auto count = llama_tokenize(vocab, prompt, static_cast<int>(std::strlen(prompt)), tokens.data(),
                                      static_cast<int>(tokens.size()), true, true);
    if (count <= 0 || count > static_cast<int>(tokens.size())) return -11;
    auto cp = llama_context_default_params();
    cp.n_ctx = cap;
    cp.n_batch = static_cast<uint32_t>(tokens.size());
    cp.n_ubatch = 256;
    cp.n_threads = cp.n_threads_batch = static_cast<int>(std::clamp(std::thread::hardware_concurrency() / 2, 1u, 8u));
    cp.abort_callback = stop_decode;
    cp.abort_callback_data = &callbacks;
    std::unique_ptr<llama_context, decltype(llama_free)> ctx(llama_init_from_model(model.get(), cp), llama_free);
    std::unique_ptr<llama_sampler, decltype(llama_sampler_free)> sampler(
        llama_sampler_chain_init(llama_sampler_chain_default_params()), llama_sampler_free);
    if (!ctx || llama_n_ctx(ctx.get()) != cap) return -10;
    event(cap == 2048 ? 5 : 6);
    if (!sampler) return -5;
    const auto json = llama_sampler_init_grammar(vocab, grammar, "root");
    if (!json) return -5;
    llama_sampler_chain_add(sampler.get(), json);
    const auto greedy = llama_sampler_init_greedy();
    if (!greedy) return -5;
    llama_sampler_chain_add(sampler.get(), greedy);
    event(3);
    auto batch = llama_batch_get_one(tokens.data(), count);
    int used = 0;
    constexpr int token_limit = 128;
    for (int i = 0; i < token_limit; ++i) {
        if (cancelled()) return -8;
        if (llama_decode(ctx.get(), batch) != 0) return -6;
        auto & next = tokens[0];
        next = llama_sampler_sample(sampler.get(), ctx.get(), -1);
        if (llama_vocab_is_eog(vocab, next)) {
            if (!used) return -7;
            event(4);
            return used;
        }
        const int size = llama_token_to_piece(vocab, next, output + used, capacity - used, 0, true);
        if (size < 0 || size > capacity - used) return -7;
        used += size;
        batch = llama_batch_get_one(&next, 1);
    }
    return -7; // A max-token stop isn't a complete reply.
}
}

extern "C" __declspec(dllexport) int crew_qat_v2(const wchar_t * directory, const char * cpu_path,
    const char * model_path, const char * prompt, char * output, int capacity, unsigned cap, Event event, Cancel cancelled) {
    try {
        return run(directory, cpu_path, model_path, prompt, output, capacity, cap, event, cancelled);
    } catch (...) {
        return -9;
    }
}